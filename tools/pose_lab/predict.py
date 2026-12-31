"""Local CPU requests, no files from the user or network services."""
from pathlib import Path
import os,sys,json
base=Path(__file__).resolve().parent
os.environ.update(IRISM_MINILM=str(base),TOKENIZERS_PARALLELISM='false',
                  OMP_NUM_THREADS='3',MKL_NUM_THREADS='3',HF_HUB_OFFLINE='1')
import torch
from torch.nn import functional as F
import numpy as np
from safetensors.torch import load_file
from kinematic import generate,DIM,load_motion
from functools import lru_cache
import encoder

def regress(model,head,sd,texts):
    if 'pool' not in sd:
        # V3 used a single embedding for all controls.
        return head(model.encode(texts)*18.)
    if sd['pool'].shape != (2,384):
        raise ValueError('Invalid V5 token pooling weights')
    x,mask=model.prefix(texts)
    for layer in model.blocks[-2:]:
        x=layer(x,mask)
    score=F.linear(x,sd['pool']).masked_fill(~mask.unsqueeze(-1),-1e4)
    weights=score.transpose(1,2).softmax(-1)
    h=F.normalize(weights@x,dim=-1)
    controls=head(h*18.)
    return torch.cat((controls[:,0,:13],controls[:,1,13:]),dim=-1)

@lru_cache(maxsize=1)
@torch.inference_mode()
def load_models():
    torch.set_num_threads(3)
    encoder.dev='cpu'
    model=encoder.Encoder()
    head=torch.nn.Sequential(torch.nn.Linear(384,512),torch.nn.GELU(),torch.nn.Linear(512,DIM))
    sd=load_file(base/'language.safetensors')
    model.blocks[-2:].load_state_dict({k:v for k,v in sd.items() if k[0].isdigit()})
    head.load_state_dict({k[5:]:v for k,v in sd.items() if k.startswith('head.')})
    return model.eval(),head.eval(),sd,load_motion(base/'motion.safetensors')

@torch.inference_mode()
def predict(text,body,arms,seed):
    model,head,sd,motion=load_models()
    t=[text]+[p for p in (body,arms) if p]
    x=(regress(model.eval(),head,sd,t)*sd['scale']+sd['mean']).numpy()
    goal=x[0].copy()
    if body:goal[:13]=x[1,:13]
    if arms:goal[13:]=x[-1,13:]
    poses=generate(base/'motion.safetensors',np.tile(goal,(4,1)),seed,device='cpu',loaded=motion)
    assert poses.shape==(4,20,3) and np.isfinite(poses).all()
    return poses.tolist()

@torch.inference_mode()
def batch(request):
    if not isinstance(request,dict):
        raise ValueError('Invalid input')
    prompts=request.get('prompts')
    seed=request.get('seed',450)
    if (not isinstance(prompts,list) or not 1<=len(prompts)<=6
            or not all(isinstance(t,str) and t.strip() and len(t)<=1024 for t in prompts)
            or type(seed) is not int or not 0<=seed<2**64):
        raise ValueError('Invalid prompts or seed')
    model,head,sd,motion=load_models()
    goal=(regress(model,head,sd,prompts)*sd['scale']+sd['mean']).numpy()
    goal=goal.repeat(4,axis=0)
    if request.get('explore') is True:
        # Symmetric samples within the control noise used during training.
        # Preserve the centre of every control; don't choose a pose by name.
        rng=np.random.default_rng(seed)
        noise=rng.standard_normal((len(prompts),2,DIM)).clip(-1.6,1.6)
        noise=np.stack((noise[:,0],-noise[:,0],noise[:,1],-noise[:,1]),axis=1)
        delta=(noise*0.215*motion[4].numpy()).astype('f')
        goal=goal+delta.reshape(-1,DIM)
    poses=generate(base/'motion.safetensors',goal,
                   seed,device='cpu',loaded=motion).reshape(len(prompts),4,20,3)
    if not np.isfinite(poses).all():
        raise ValueError('Non-finite poses')
    return poses.tolist()

def serve():
    load_models()
    stream=sys.stdin.buffer
    while True:
        line=stream.readline(131073)
        if not line:
            break
        try:
            if len(line)>131072:
                while line and not line.endswith(b'\n'):
                    line=stream.readline(131073)
                raise ValueError('Request too long')
            response=json.dumps(batch(json.loads(line)),allow_nan=False,separators=(',',':'))
        except (ValueError,TypeError,OverflowError,RuntimeError,RecursionError):
            # One response per input line, no prompt, exception or previous result echoed.
            response='[]'
        del line
        print(response,flush=True)
        del response

if __name__=='__main__':
    if sys.argv[1:]==['--serve']:
        serve()
    else:
        text,body,arms,seed=json.loads(sys.stdin.buffer.read(32768))
        if not all(isinstance(s,str) and len(s)<=1024 for s in [text,body,arms]) or not text.strip():
            raise ValueError('Invalid input')
        sys.stdout.write(json.dumps(predict(text,body,arms,int(seed)),allow_nan=False))

