"""Geometry only. No tokenizer, prompt, action vocabulary, class ID or asset database."""
import numpy as np
import torch
from torch import nn
from safetensors.torch import load_file
PARENTS = np.array([0,1,2,1,4,5,6,1,8,9,10,0,12,13,14,0,16,17,18])
DIM=32

def unit(x):
    return x/np.maximum(np.linalg.norm(x,axis=-1,keepdims=True),1e-7)

def joints(x,scale):
    d=unit(x[...,:57].reshape(*x.shape[:-1],19,3))
    out=np.zeros((*d.shape[:-2],20,3),dtype=x.dtype)
    for j,parent in enumerate(PARENTS):
        out[...,j+1,:]=out[...,parent,:]+d[...,j,:]*scale[j]
    out[...,1]+=np.maximum(.03-out[...,1].min(-1),x[...,57])[...,None]
    return out

def controls(q):
    # Lower body in figure space. Upper limbs in chest frame, so the same arm
    # relationship survives a different torso lean, world rotation or translation.
    up=unit(q[:,2]-q[:,0])
    front=unit(np.cross(q[:,8]-q[:,4],up))
    basis=np.stack([np.cross(up,front),up,front],axis=-1)
    shoulder=(q[:,4]+q[:,8])/2
    targets=(q[:,[7,11,5,9]]-shoulder[:,None])@basis
    palms=unit((q[:,[7,11]]-q[:,[6,10]])@basis)
    separation=np.linalg.norm(q[:,7]-q[:,11],axis=1)
    feet=q[:,[14,18]]-q[:,0:1]
    y=np.c_[q[:,0,1],up,front[:,0],feet.reshape(len(q),6),q[:,[13,17],2]-q[:,0:1,2],
            targets.reshape(len(q),12),palms.reshape(len(q),6),separation]
    assert y.shape[1]==DIM and np.isfinite(y).all()
    return y.astype('f')

class Denoiser(nn.Module):
    def __init__(self,width=1024):
        super().__init__()
        if width not in (1024,1536):
            raise ValueError("Unknown pose denoiser width")
        d=width
        self.start=nn.Linear(58+64+DIM,d)
        self.blocks=nn.ModuleList(nn.Sequential(nn.LayerNorm(d),nn.Linear(d,d*2),
                   nn.SiLU(),nn.Linear(d*2,d)) for _ in range(5))
        self.end=nn.Sequential(nn.LayerNorm(d),nn.Linear(d,58))
        self.register_buffer('freq',torch.arange(1,33)*torch.pi)
    def forward(self,noisy,t,goal):
        phase=t*self.freq
        h=self.start(torch.cat((noisy,phase.sin(),phase.cos(),goal),1))
        for block in self.blocks: h=h+block(h)
        return self.end(h)

@torch.no_grad()
def load_motion(weights, device='cpu'):
    sd=load_file(weights,device='cpu')
    mean,std,mu,scale,bones=[sd.pop(k).to(device) for k in ('mean','std','control_mean','control_scale','lengths')]
    net=Denoiser(sd["start.weight"].shape[0])
    net.load_state_dict(sd)
    net.to(device).eval()
    return net,mean,std,mu,scale,bones

@torch.no_grad()
def generate(weights,targets,seed=450,steps=24,device='cuda',*,loaded=None):
    """Pass a loaded network for service mode. Never retain targets or noise."""
    net,mean,std,mu,scale,bones = load_motion(weights,device) if loaded is None else loaded
    goals=torch.as_tensor(targets,dtype=torch.float32,device=device)
    if goals.ndim!=2 or goals.shape[1]!=DIM or not torch.isfinite(goals).all():
        raise ValueError("Expected N × 32 finite geometric constraints")
    z=((goals-mu)/scale).clamp(-5,5)*1.75
    rng=torch.Generator(device=device).manual_seed(seed)
    x=torch.randn(len(goals),58,device=device,generator=rng)
    t=torch.linspace(1.,0.,steps+1,device=device)
    a,s=(t*torch.pi/2).cos(),(t*torch.pi/2).sin()
    for i in range(steps):
        clean=net(x,t[i].expand(len(goals),1),z)
        x=a[i+1]*clean+s[i+1]*(x-a[i]*clean)/s[i]
    return joints((x*std+mean).cpu().numpy(),bones.cpu().numpy())
