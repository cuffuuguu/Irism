//! PNG iTXt using the PLUS Data Mining property in IPTC Photo Metadata.
//! See https://ns.useplus.org/LDF/ldf-XMPSpecification (Data Mining).
//! Only the AI/ML training restriction matches Irism's existing checkbox.
//! There is no opt-in to other uses and no personal information in the packet.
use quick_xml::{
    events::Event,
    name::{
        Namespace,
        ResolveResult::{Bound, Unknown},
    },
    reader::NsReader,
};

pub(super) const PLUS: &str = "http://ns.useplus.org/ldf/xmp/1.0/";
const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
const RESTRICTION: &str = "http://ns.useplus.org/ldf/vocab/DMI-PROHIBITED-AIMLTRAINING";
pub(crate) const KEY: &str = "XML:com.adobe.xmp";
pub(crate) const PACKET: &str = concat!(
    "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n",
    r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about="" xmlns:plus="http://ns.useplus.org/ldf/xmp/1.0/">
   <plus:DataMining>http://ns.useplus.org/ldf/vocab/DMI-PROHIBITED-AIMLTRAINING</plus:DataMining>
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>
<?xpacket end="r"?>"#
);

pub(super) fn has_notice(chunks: &[png::text_metadata::ITXtChunk]) -> bool {
    // The PNG profile recommends one uncompressed iTXt packet with no
    // language tag or translation. Never expand a compressed metadata blob.
    let mut packets = chunks.iter().filter(|p| p.keyword == KEY);
    let Some(p) = packets.next() else {
        return false;
    };
    packets.next().is_none()
        && !p.compressed
        && p.language_tag.is_empty()
        && p.translated_keyword.is_empty()
        && p.get_text().is_ok_and(|xml| parse(&xml) == Some(true))
}

#[derive(Clone, Copy, PartialEq)]
enum Scope {
    Packet,
    Graph,
    Description,
    DataMining,
    Other,
}

// Recognize a simple property of the current asset only. A string search
// would also hit comments, a thumbnail's description, or lookalike namespaces.
// Ambiguous / unsupported packets don't contribute a positive result.
fn parse(xml: &str) -> Option<bool> {
    use Scope::*;
    if xml.len() > 256 * 1024 {
        return None;
    }
    let mut r = NsReader::from_str(xml);
    r.config_mut().check_comments = true;
    r.config_mut().expand_empty_elements = true;
    let mut path = Vec::new();
    let mut root = false;
    let mut graph = false;
    let mut found = false;
    loop {
        match r.read_event().ok()? {
            Event::Start(e) => {
                if path.len() >= 32 || (path.is_empty() && root) {
                    return None;
                }
                root = true;
                let (ns, local) = r.resolver().resolve_element(e.name());
                let current = match (path.last(), ns, local.as_ref()) {
                    (None, Bound(Namespace("adobe:ns:meta/")), "xmpmeta") => Packet,
                    (None | Some(Packet), Bound(Namespace(RDF)), "RDF") if !graph => {
                        graph = true;
                        Graph
                    }
                    (Some(Graph), Bound(Namespace(RDF)), "Description") => Description,
                    (Some(Description), Bound(Namespace(PLUS)), "DataMining") if !found => {
                        DataMining
                    }
                    (_, Unknown(_), _) | (_, Bound(Namespace(PLUS)), "DataMining") => return None,
                    (Some(Description | Other), _, _) => Other,
                    _ => return None,
                };
                for a in e.attributes() {
                    let a = a.ok()?;
                    if a.key.as_namespace_binding().is_some() {
                        continue;
                    }
                    let (ns, key) = r.resolver().resolve_attribute(a.key);
                    match (current, ns, key.as_ref()) {
                        (Description, Bound(Namespace(RDF)), "about") if a.value.is_empty() => {}
                        (Description, Bound(Namespace(PLUS)), "DataMining")
                        | (DataMining, Bound(Namespace(RDF)), "resource")
                            if !found && a.value == RESTRICTION =>
                        {
                            found = true
                        }
                        (_, Unknown(_), _)
                        | (_, Bound(Namespace(PLUS)), "DataMining")
                        | (DataMining, _, _)
                        | (Description, Bound(Namespace(RDF)), _) => return None,
                        _ => {}
                    }
                }
                path.push(current);
            }
            Event::Text(t) => match (path.last(), t.trim()) {
                (_, "") | (Some(Other), _) => {}
                (Some(DataMining), RESTRICTION) if !found => found = true,
                _ => return None,
            },
            Event::End(_) => {
                if path.pop()? == DataMining && !found {
                    return None;
                }
            }
            Event::Comment(_) => {}
            Event::Decl(_) if !root => {}
            Event::PI(_) if path.is_empty() => {}
            Event::CData(_) | Event::GeneralRef(_) if path.last() == Some(&Other) => {}
            Event::Eof => return (path.is_empty() && graph).then_some(found),
            _ => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_scope_and_subject() {
        assert_eq!(parse(PACKET), Some(true));
        let renamed = PACKET
            .replace("plus:", "p:")
            .replace("xmlns:plus", "xmlns:p");
        assert_eq!(parse(&renamed), Some(true));
        let property = format!("<plus:DataMining>{RESTRICTION}</plus:DataMining>");
        let compact = PACKET.replace(&property, "").replace(
            "rdf:about=\"\"",
            &format!("rdf:about=\"\" plus:DataMining=\"{RESTRICTION}\""),
        );
        assert_eq!(parse(&compact), Some(true));
        let resource = PACKET.replace(
            &property,
            &format!("<plus:DataMining rdf:resource=\"{RESTRICTION}\"/>"),
        );
        assert_eq!(parse(&resource), Some(true));
        for wrong in [
            PACKET.replace(PLUS, "urn:unrelated"),
            PACKET.replace(RDF, "urn:other"),
            PACKET.replace("rdf:about=\"\"", "rdf:about=\"other-image.png\""),
            PACKET.replace("AIMLTRAINING", "GENAIMLTRAINING"),
            PACKET.replace(RESTRICTION, "http://ns.useplus.org/ldf/vocab/DMI-ALLOWED"),
            PACKET.replace(RESTRICTION, &format!("{RESTRICTION}-OTHER")),
            PACKET.replace(&property, &format!("<!-- {property} -->")),
            PACKET.replace(&property, &format!("<plus:Other>{property}</plus:Other>")),
            PACKET.replace(&property, &format!("{property}{property}")),
            PACKET.replace(
                &property,
                &format!("<plus:Other>{RESTRICTION}</plus:Other>"),
            ),
            PACKET.replace(
                &property,
                &format!("<plus:DataMining>{RESTRICTION}<x:extra/></plus:DataMining>"),
            ),
            PACKET.replace("</rdf:RDF>", ""),
            format!("<!DOCTYPE ignored>{PACKET}"),
            format!("{PACKET}{PACKET}"),
        ] {
            assert_ne!(parse(&wrong), Some(true), "{wrong}");
        }
    }
}
