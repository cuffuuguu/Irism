"""Shared offline MiniLM implementation. No pose names, labels or training tables."""
import os
from pathlib import Path
import torch
from torch import nn
from torch.nn import functional as F
from tokenizers import Tokenizer
from safetensors.torch import load_file
BASE = Path(os.getenv("IRISM_MINILM", str(Path.home()/'.cache/huggingface/hub/models--sentence-transformers--paraphrase-multilingual-MiniLM-L12-v2/snapshots/86741b4e3f5cb7765a600d3a3d55a0f6a6cb443d')))
dev='cuda'
class Block(nn.Module):
    def __init__(self):
        super().__init__()
        self.qkv=nn.Linear(384,1152)
        self.out=nn.Linear(384,384)
        self.up=nn.Linear(384,1536)
        self.down=nn.Linear(1536,384)
        self.ln1=nn.LayerNorm(384,eps=1e-12)
        self.ln2=nn.LayerNorm(384,eps=1e-12)
    def forward(self,x,m):
        b,l,d=x.shape
        q,k,v=self.qkv(x).reshape(b,l,3,12,32).permute(2,0,3,1,4).unbind()
        att=F.scaled_dot_product_attention(q,k,v,attn_mask=m[:,None,None,:])
        x=self.ln1(x+self.out(att.transpose(1,2).reshape(b,l,d)))
        return self.ln2(x+self.down(F.gelu(self.up(x))))

class Encoder(nn.Module):
    """BERT from local safetensors. Mean-pool only non-padding tokens."""
    def __init__(self):
        super().__init__()
        tok=Tokenizer.from_file(str(BASE/'tokenizer.json'))
        self.tok=tok.compile() if hasattr(tok,'compile') else tok
        w=load_file(BASE/'model.safetensors')
        self.word=nn.Embedding.from_pretrained(w['embeddings.word_embeddings.weight'])
        self.register_buffer('pos',w['embeddings.position_embeddings.weight']+w['embeddings.token_type_embeddings.weight'][0])
        self.ln=nn.LayerNorm(384,eps=1e-12)
        self.ln.load_state_dict({k:w['embeddings.LayerNorm.'+k] for k in ['weight','bias']})
        self.blocks=nn.ModuleList(Block() for _ in range(12))
        for i,layer in enumerate(self.blocks):
            p=f'encoder.layer.{i}.'
            sd={}
            for k in ['weight','bias']:
                sd['qkv.'+k]=torch.cat([w[p+'attention.self.'+x+'.'+k] for x in ['query','key','value']])
                for key,name in zip(['out','ln1','up','down','ln2'],['attention.output.dense','attention.output.LayerNorm','intermediate.dense','output.dense','output.LayerNorm']):
                    sd[key+'.'+k]=w[p+name+'.'+k]
            layer.load_state_dict(sd)
        self.requires_grad_(False)
        for layer in self.blocks[-2:]: layer.requires_grad_(True)
    @torch.no_grad()
    def prefix(self,texts):
        ids=[list(e.ids) for e in self.tok.encode_batch(texts)]
        n=min(128,max(map(len,ids)))
        ids=[s[:n-1]+[s[-1]] if len(s)>n else s for s in ids]
        j=torch.tensor([s+[0]*(n-len(s)) for s in ids],device=dev)
        m=torch.arange(n,device=dev)[None,:]<torch.tensor(list(map(len,ids)),device=dev)[:,None]
        x=self.ln(self.word(j)+self.pos[:n])
        for layer in self.blocks[:-2]: x=layer(x,m)
        return x,m
    def forward(self,x,m):
        for layer in self.blocks[-2:]: x=layer(x,m)
        return F.normalize((x*m.unsqueeze(-1)).sum(1),dim=-1)
    @torch.no_grad()
    def encode(self,texts):
        return torch.cat([self(*self.prefix(texts[i:i+128])) for i in range(0,len(texts),128)])
