//! Deletion is limited to independently owned, ordinary raster leaves. CSP
//! stores other objects by layer ID and UUID, including references outside
//! the sibling tree. Validate every removal before unlinking the first row.
use super::*;
use csp_format::database::{quote, table_exists, value_as_text};
use std::collections::BTreeSet;

fn csp_index_trigger(sql: &str) -> bool {
    // Known CSP bookkeeping only. Match the action too, not just its name.
    for (column, table) in [
        ("BlockData", "Offscreen"),
        ("VectorData", "VectorObjectList"),
    ] {
        for (verb, action) in [
            ("Delete", "DELETE".to_owned()),
            ("Update", format!("UPDATE OF {column}")),
        ] {
            let known = format!(
                "CREATE TRIGGER External{verb}Of{column}On{table} {action} ON {table} BEGIN INSERT INTO RemovedExternal(ExternalID) VALUES(OLD.{column}); END"
            );
            if sql == known {
                return true;
            }
        }
    }
    false
}

fn check_schema(file: &Clip) -> io::Result<()> {
    let db = file.database();
    let mut stmt = db
        .prepare("SELECT type,name,sql FROM sqlite_master WHERE type IN ('table','trigger','view')")
        .map_err(err)?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })
        .map_err(err)?;
    for row in rows {
        let (kind, table, sql) = row.map_err(err)?;
        if kind == "trigger" && csp_index_trigger(&sql) {
            continue;
        }
        if kind != "table" {
            return Err(unsupported());
        }
        match table.as_str() {
            "ExternalTableAndColumnName"
            | "RemovedExternal"
            | "ExternalChunk"
            | "Project"
            | "sqlite_sequence"
            | "CanvasItemBank"
            | "Canvas"
            | "CanvasPreview"
            | "BrushStyleManager"
            | "BrushStyle"
            | "Layer"
            | "Mipmap"
            | "MipmapInfo"
            | "Offscreen"
            | "LayerThumbnail"
            | "VectorObjectList"
            | "LayerCompManager"
            | "ElemScheme"
            | "ParamScheme" => (),
            "AnimationCutBank" => {
                let live:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM AnimationCutBank WHERE Enable OR FirstTimeLine OR FirstScenario)",[],|r|r.get(0)).map_err(err)?;
                if live {
                    return Err(unsupported());
                }
            }
            // Includes layer comps, animation tracks, timelines, 3D objects,
            // linked items and future tables whose references are unknown.
            _ => {
                let occupied: bool = db
                    .query_row(
                        &format!("SELECT EXISTS(SELECT 1 FROM {})", quote(&table)),
                        [],
                        |r| r.get(0),
                    )
                    .map_err(err)?;
                if occupied {
                    return Err(unsupported());
                }
            }
        }
    }
    Ok(())
}

fn owned(file: &Clip, table: &str, id: i64) -> io::Result<BTreeSet<i64>> {
    let mut stmt = file
        .database()
        .prepare(&format!(
            "SELECT MainId,CanvasId FROM {} WHERE LayerId=?1",
            quote(table)
        ))
        .map_err(err)?;
    let mut ids = BTreeSet::new();
    let rows = stmt
        .query_map([id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))
        .map_err(err)?;
    for row in rows {
        let (number, canvas) = row.map_err(err)?;
        if number <= 0 || canvas != file.canvas.main_id || !ids.insert(number) {
            return Err(unsupported());
        }
    }
    Ok(ids)
}

fn plain(file: &Clip, id: i64, refs: &BTreeMap<String, usize>) -> io::Result<()> {
    let layer = file.layers.get(id).ok_or_else(unsupported)?;
    let db = file.database();
    let t = layer.row.int("LayerRenderThumbnail");
    let m = layer.render_mipmap;
    if layer.kind != LayerKind::Raster
        || layer.layer_type != 1
        || layer.first_child != 0
        || layer.folder_flags != 0
        || layer.clipping
        || layer.locked
        || layer.has_mask()
        || file
            .layers
            .get(layer.next)
            .is_some_and(|upper| upper.clipping)
        || layer.row.int("LayerLayerMaskThumbnail") != 0
        || layer.row.int("CanvasId") != file.canvas.main_id
        || layer.row.int("LayerVisibility") & !1 != 0
        || [
            "DraftLayer",
            "LayerMasking",
            "LayerEffectAttached",
            "FirstLayerObject",
            "ResizableOriginalMipmap",
            "ComicFrameLineMipmap",
            "TimeLineOriginalMipmap",
            "TimeLineOriginalMaskMipmap",
            "VectorNormalStrokeIndex",
            "VectorNormalFillIndex",
            "VectorNormalBalloonIndex",
            "MaterialContentType",
            "SpecialRenderType",
        ]
        .iter()
        .any(|field| layer.row.truthy(field))
    {
        return Err(unsupported());
    }
    // The default LightTableInfo is an empty list. Any other embedded data
    // could refer to strokes, rulers, materials or objects that must survive.
    for (column, value) in layer.row.iter() {
        if let rusqlite::types::Value::Blob(bytes) = value {
            if bytes.is_empty()
                || column == "LayerUuid"
                || (column == "LightTableInfo"
                    && bytes.as_slice()
                        == [
                            1, 1, 1, 8, b't', b'y', b'p', b'e', b'n', b'a', b'm', b'e', 6, 0, 0,
                        ])
            {
                continue;
            }
            return Err(unsupported());
        }
    }
    if table_exists(db, "VectorObjectList").map_err(err)?
        && db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM VectorObjectList WHERE LayerId=?1)",
                [id],
                |r| r.get::<_, bool>(0),
            )
            .map_err(err)?
    {
        return Err(unsupported());
    }
    let mip = file.mipmap(m).map_err(err)?.ok_or_else(unsupported)?;
    let thumb = file
        .row("LayerThumbnail", t)
        .map_err(err)?
        .ok_or_else(unsupported)?;
    let mut offscreens = BTreeSet::from([thumb.int("ThumbnailOffscreen")]);
    let mut infos = BTreeSet::new();
    for level in &mip.levels {
        if !infos.insert(level.info_id) || !offscreens.insert(level.offscreen) {
            return Err(unsupported());
        }
    }
    if infos.is_empty()
        || mip.count != infos.len() as i64
        || owned(file, "Mipmap", id)? != BTreeSet::from([m])
        || owned(file, "LayerThumbnail", id)? != BTreeSet::from([t])
        || owned(file, "MipmapInfo", id)? != infos
        || owned(file, "Offscreen", id)? != offscreens
    {
        return Err(unsupported());
    }
    // Detect aliasing at each level, including internal nodes of a different
    // mip chain that point into the middle of this layer's backing store.
    let shared:bool=db.query_row(
        "SELECT EXISTS(SELECT 1 FROM Layer WHERE MainId<>?1 AND
           (LayerRenderMipmap=?2 OR LayerLayerMaskMipmap=?2 OR LayerRenderThumbnail=?3 OR LayerLayerMaskThumbnail=?3))
        OR EXISTS(SELECT 1 FROM Mipmap WHERE LayerId<>?1 AND BaseMipmapInfo IN
           (SELECT MainId FROM MipmapInfo WHERE LayerId=?1))
        OR EXISTS(SELECT 1 FROM MipmapInfo WHERE LayerId<>?1 AND
           (NextIndex IN (SELECT MainId FROM MipmapInfo WHERE LayerId=?1)
           OR Offscreen IN (SELECT MainId FROM Offscreen WHERE LayerId=?1)))
        OR EXISTS(SELECT 1 FROM LayerThumbnail WHERE LayerId<>?1 AND ThumbnailOffscreen IN
           (SELECT MainId FROM Offscreen WHERE LayerId=?1))",params![id,m,t],|r|r.get(0)).map_err(err)?;
    if shared {
        return Err(unsupported());
    }
    // A raster's render cache can also be borrowed by a frame, material or
    // timeline. These optional columns are absent in many older documents.
    // Include declared future layer links instead of assuming that the two
    // standard render and mask columns are the only possible owners.
    for (name, _) in csp_format::database::columns(db, "Layer").map_err(err)? {
        let target = if name.ends_with("Mipmap") {
            m
        } else if name.ends_with("Thumbnail") {
            t
        } else {
            continue;
        };
        if matches!(
            name.as_str(),
            "LayerRenderMipmap"
                | "LayerLayerMaskMipmap"
                | "LayerRenderThumbnail"
                | "LayerLayerMaskThumbnail"
        ) {
            continue;
        }
        let sql = format!(
            "SELECT EXISTS(SELECT 1 FROM Layer WHERE {}=?1)",
            quote(&name)
        );
        if db
            .query_row(&sql, [target], |row| row.get::<_, bool>(0))
            .map_err(err)?
        {
            return Err(unsupported());
        }
    }
    for off in offscreens {
        let row = file
            .row("Offscreen", off)
            .map_err(err)?
            .ok_or_else(unsupported)?;
        if let Some(key) = row.get("BlockData").and_then(value_as_text)
            && !key.is_empty()
            && refs.get(&key) != Some(&1)
        {
            return Err(unsupported());
        }
    }
    Ok(())
}

pub(super) fn apply(file: &mut Clip, removals: &[i64]) -> io::Result<()> {
    check_schema(file)?;
    let mut refs = BTreeMap::new();
    for (_, _, key) in file.external_references().map_err(err)? {
        *refs.entry(key).or_insert(0) += 1;
    }
    let mut refresh = patch::Thumbnails::default();
    for &id in removals {
        plain(file, id, &refs)?;
        let parent = file.layer_parent(id).map_err(err)?;
        refresh.mark(file, parent, false)?;
    }
    for &id in removals {
        file.remove_layer(id).map_err(err)?;
    }
    refresh.apply(file)?;
    Ok(())
}
