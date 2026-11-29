# EN I/H tables: tabulated A vs geometry, W_el,z vs 2 I_z/b, and how many decimals each column carries
import sys,glob,tomllib,math,collections
fams=['ipe','ipeA','ipeAA','ipeO','ipeV','heA','heAA','heB','heM','heX','hd','hl','hp','ub','uc']
tot=collections.Counter(); 
for f in fams:
    p=glob.glob(sys.argv[1]+f'/structural.tables.en.{f}.cruncha.md')[0]
    T=tomllib.loads(open(p,encoding='utf-8').read().split('+++',2)[1])['table']; v=[c['var'] for c in T['columns']]
    g=lambda r,k:r[1+v.index(k)]
    ea=[];ez=[]
    for r in T['rows']:
        h,b,tw,tf,rr,A=[g(r,k) for k in ('h','b','t_w','t_f','r','A')]
        geo=(2*b*tf+(h-2*tf)*tw+(4-math.pi)*rr*rr)/100
        ea.append((A-geo)/geo*100)
        ez.append((g(r,'W_(el,z)')-2*g(r,'I_z')/(b/10))/(2*g(r,'I_z')/(b/10))*100)
    print(f'{f:6s} n={len(ea):3d}  A vs geometry: min {min(ea):+.2f}% max {max(ea):+.2f}%   W_el,z vs 2Iz/b: min {min(ez):+.2f}% max {max(ez):+.2f}%')
p=glob.glob(sys.argv[1]+'/structural.tables.en.ipe.cruncha.md')[0]
T=tomllib.loads(open(p,encoding='utf-8').read().split('+++',2)[1])['table']
print('IPE columns, max significant figures seen:')
for j,c in enumerate(T['columns']):
    sig=max(len(repr(r[1+j]).replace('.','').lstrip('0')) for r in T['rows'] if not isinstance(r[1+j],str))
    print(f"  {c['var']}:{sig}",end='')
print()
