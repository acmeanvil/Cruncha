import sys,tomllib,glob,re
root=sys.argv[1]
n=0
for p in sorted(glob.glob(root+'/**/*.cruncha.md',recursive=True)):
    t=open(p,encoding='utf-8').read()
    fm=t.split('+++',2)[1]
    try: m=tomllib.loads(fm)
    except Exception as e:
        print('TOMLERR',p,e); continue
    if 'table' in m: continue
    n+=1
    tests=m.get('tests',[])
    sp=p.replace(root+'/','')
    if not tests: print('NOTESTS',sp); continue
    outs=set(m.get('outputs',[])); ins=set(m.get('inputs',[]))
    allexp=set()
    for c in tests:
        e=c.get('expect',{})
        allexp|=set(e)
        if not e and not c.get('figures'): print('NOEXPECT',sp,c['name'], 'checks=',c.get('checks'))
        if e and set(e)<=ins: print('ONLYINPUTS',sp,c['name'])
    miss=outs-allexp
    if miss and len(miss)>=max(1,len(outs)//2): print('UNTESTED_OUTPUTS',sp,sorted(miss), 'of',len(outs))
    if not any('source' in c and not c['source'].lower().startswith(('by hand','lacewing')) for c in tests):
        print('NO_PUBLISHED_SOURCE',sp, [c.get('source','')[:60] for c in tests][:2])
print(n,'templates')
