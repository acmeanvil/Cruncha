# print a table template's header, columns and selected rows
import sys,tomllib
p=sys.argv[1]; pats=sys.argv[2:]
t=open(p,encoding='utf-8').read().split('+++',2)
m=tomllib.loads(t[1]); T=m['table']
print('==',m['id'],'|',m['title'],'| unit',T.get('unit'),'| rows',len(T['rows']))
print('source:',T.get('source'),'| notes:',str(T.get('notes'))[:300])
print('cols:',[(c.get('var'),c.get('unit'),c.get('limit','')) for c in T['columns']])
for r in T['rows']:
    if any(r[0]==q or (q.endswith('*') and r[0].startswith(q[:-1])) for q in pats): print(r)
if not pats:
    for r in T['rows'][:3]: print(r)
body=t[2].strip()
if body: print('BODY:',body[:1500])
