# EN shape tables: compare the tabulated radii of gyration with sqrt(I/A) from the same row.
# usage: python3 -I en_radii.py <templates/structural/shapes/en>
import sys,glob,tomllib,math
n=0; trunc=0; rounded=0; other=0; worst=(0,None); examples=[]
for p in sorted(glob.glob(sys.argv[1]+'/*.cruncha.md')):
    T=tomllib.loads(open(p,encoding='utf-8').read().split('+++',2)[1])['table']
    v=[c['var'] for c in T['columns']]
    for pair in (('i_y','I_y'),('i_z','I_z')):
        if pair[0] not in v or 'A' not in v: continue
        for r in T['rows']:
            i=r[1+v.index(pair[0])]; I=r[1+v.index(pair[1])]; A=r[1+v.index('A')]
            if '' in (i,I,A): continue
            calc=math.sqrt(I/A); n+=1
            t=math.floor(calc*10+1e-9)/10; rd=round(calc,1)
            if abs(i-t)<1e-9 and abs(t-rd)>1e-9: trunc+=1
            elif abs(i-rd)<1e-9 and abs(t-rd)>1e-9: rounded+=1
            elif abs(i-rd)>0.011: other+=1
            err=(i-calc)/calc
            if err<worst[0]: worst=(err,(r[0],pair[0],i,round(calc,3)))
            if r[0] in ('IPE 200','IPE 300','HE 200 B','HE 300 B','HE 100 A','UPN 100') : examples.append((r[0],pair[0],i,round(calc,3),f'{err*100:.2f}%'))
print('rows compared',n)
print('tabulated value is sqrt(I/A) cut to 1 decimal where rounding would go up:',trunc)
print('tabulated value is sqrt(I/A) rounded up to 1 decimal:',rounded)
print('neither (differs from the rounded value by more than 0.01 cm):',other)
print('largest shortfall:',worst)
for e in examples: print(e)
