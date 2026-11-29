import sys,tomllib,glob
root=sys.argv[1]; ids=sys.argv[2:]
for i in ids:
    p=glob.glob(f'{root}/**/{i}.cruncha.md',recursive=True)[0]
    m=tomllib.loads(open(p,encoding='utf-8').read().split('+++',2)[1])
    c=m['tests'][0]
    print('##',i,'|',c['name'][:70],'| tol',c.get('tolerance'),'| ntests',len(m['tests']))
    print('  in:',c.get('inputs')); print('  exp:',c.get('expect'))
