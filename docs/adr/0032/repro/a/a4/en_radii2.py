import sys,glob,tomllib,math,collections
for p in sorted(glob.glob(sys.argv[1]+'/*.cruncha.md')):
    T=tomllib.loads(open(p,encoding='utf-8').read().split('+++',2)[1])['table']
    v=[c['var'] for c in T['columns']]
    out=[]
    for a,b in (('i_y','I_y'),('i_z','I_z')):
        if a not in v: continue
        errs=[]; dec=collections.Counter()
        for r in T['rows']:
            i=r[1+v.index(a)]; I=r[1+v.index(b)]; A=r[1+v.index('A')]
            if '' in (i,I,A): continue
            errs.append((i-math.sqrt(I/A))/math.sqrt(I/A)*100)
            s=repr(i); dec[len(s.split('.')[1]) if '.' in s else 0]+=1
        out.append(f"{a}: n={len(errs)} err% min {min(errs):.2f} max {max(errs):.2f} decimals {dict(dec)}")
    print(p.split('.')[-3], '|', ' | '.join(out))
