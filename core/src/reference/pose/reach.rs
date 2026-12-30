//! A hand-constraint modifier on the existing forward reach. A box is an
//! editable proxy for the user's own prop. There is no extra body template.
use super::*;
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub struct ReachGrip{
    pub left:bool,
    pub paired:bool,
}
impl ReachGrip{
    pub fn label(self,l:Lang)->&'static str {
        match (self.paired,self.left,l){
            (true,_,Lang::Zh)=>"雙手持物瞄準",(true,_,Lang::ZhHans)=>"双手持物瞄准",(true,_,Lang::Ja)=>"両手で構える",(true,_,Lang::Ko)=>"두 손으로 조준",(true,_,Lang::En)=>"Two-handed aim",
            (_,true,Lang::Zh)=>"左手持物瞄準",(_,true,Lang::ZhHans)=>"左手持物瞄准",(_,true,Lang::Ja)=>"左手で構える",(_,true,Lang::Ko)=>"왼손 조준",(_,true,Lang::En)=>"Left-handed aim",
            (_,_,Lang::Zh)=>"右手持物瞄準",(_,_,Lang::ZhHans)=>"右手持物瞄准",(_,_,Lang::Ja)=>"右手で構える",(_,_,Lang::Ko)=>"오른손 조준",(_,_,Lang::En)=>"Right-handed aim",
        }
    }
    pub(in crate::reference) fn guide(self,f:&Figure)->Prop{
        let [_,_,wrist,palm]=ARMS[self.left as usize].map(|j|f[j]);
        let axis=f.axes();
        let front=(palm-wrist).try_normalize().unwrap_or(axis*Vec3::Z);
        let right=(axis*Vec3::Y).cross(front).try_normalize().unwrap_or(axis*Vec3::X);
        let up=front.cross(right).normalize_or_zero();
        let basis=Quat::from_rotation_y(f.yaw.to_radians())*
           Quat::from_mat3(&glam::Mat3::from_cols(right,up,front));
        let (yaw,pitch,roll)=basis.to_euler(glam::EulerRot::YXZ);
        let centre=wrist.lerp(palm,0.74)+right*if self.left{-0.024}else{0.024};
        let mut p=Prop::new(PropKind::Box,f.world(centre+up*0.022+front*0.069));
        p.scale=vec3(0.084,0.086,0.326)*f.scale;
        p.yaw=yaw.to_degrees();p.pitch=pitch.to_degrees();p.roll=roll.to_degrees();p.tint=[77,93,112];
        p
    }
}
impl Figure{
    pub fn set_reach(&mut self,grip:ReachGrip){
        if self.limb_locks[..2].contains(&true) {return;}
        self.set_gesture(Gesture3::Point);
        self.reach=Some(grip);
        let axis=self.axes();
        let top=(self[Joint::ShoulderR]+self[Joint::ShoulderL])*0.5;
        for (i,chain) in ARMS.iter().enumerate() {
            let [shoulder,elbow,wrist,palm]=*chain;
            let primary=i==grip.left as usize;
            let sign=if i==1{1.}else{-1.};
            if !primary && !grip.paired {
                let resting=Self::new(self.pose,Gesture3::Relax);
                let [a,b,c,d]=chain.map(|j|resting[j]);
                let rotation=axis*resting.axes().conjugate();
                self[elbow]=self[shoulder]+rotation*(b-a);
                self[wrist]=self[elbow]+rotation*(c-b);
                self[palm]=self[wrist]+rotation*(d-c);
                continue;
            }
            let width=if grip.paired {0.041}else{0.139};
            let direction=vec3(sign*width,if primary{0.071}else{0.062},if primary{0.506}else{0.489});
            let target=top+axis*direction;
            let pole=top+axis*vec3(sign*0.333,-0.237,0.183);
            let (b,c)=solve(self[shoulder],target,pole,UPPER_ARM,FOREARM);
            self[elbow]=b;
            self[wrist]=c;
            self[palm]=c+axis*Vec3::Z*HAND;
        }
    }
}
