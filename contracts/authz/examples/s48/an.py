import json,sys,re,collections as C
from datetime import datetime
B='/private/tmp/claude-501/s/197626335607/scratchpad/lg/'
def ts(s): return datetime.fromisoformat(re.sub(r'(\.\d{6})\d*Z',r'\1+00:00',s)).timestamp()
for d in ('a1','a2'):
    print('==',d)
    m=C.Counter();codes=C.Counter();per=C.defaultdict(lambda:C.defaultdict(list))
    for l in open(B+d+'/spicedb.log'):
        try:j=json.loads(l)
        except: continue
        if 'grpc.method' in j and j.get('message')=='finished call':
            k=j['grpc.method'];m[k]+=1;codes[k,j['grpc.code']]+=1
            t=ts(j['grpc.start_time']); per[int(t)//5][k].append(j['grpc.time_ms'])
    print(m,codes)
    slow=C.defaultdict(list)
    for l in open(B+d+'/kizuna.log'):
        l=re.sub(r'\x1b\[[0-9;]*m','',l)
        x=re.match(r'(\S+)\s+WARN.*slow handler handler="ws\.messaging\.(\w+)" elapsed_ms=(\d+)',l)
        if x: slow[int(ts(x[1]))//5,x[2]].append(int(x[3]))
    keys=sorted(per); 
    for b in keys:
        c=per[b].get('CheckBulkPermissions',[]);
        s=sorted(c); o={k:len(v) for k,v in per[b].items() if k not in('CheckBulkPermissions','ReadSchema')}
        ss=slow.get((b,'subscribe_channels'),[]);sm=slow.get((b,'send_message'),[])
        if s or ss or sm: print(datetime.utcfromtimestamp(b*5).time(),'checks',len(s),'p50/p95/max',(s[len(s)//2],s[int(len(s)*.95)],s[-1]) if s else '-',o,'slowsub',len(ss),'slowsend',len(sm),max(sm) if sm else '')
