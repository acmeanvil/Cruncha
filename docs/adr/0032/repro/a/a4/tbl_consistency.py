# internal consistency of generated shape/pipe tables: r = sqrt(I/A), S = 2I/d, h_o = d - t_f, pipe weight
# usage: python3 -I tbl_consistency.py <templates dir>
import sys,glob,tomllib,math
def load(p):
    m=tomllib.loads(open(p,encoding='utf-8').read().split('+++',2)[1]); return m,m.get('table')
def chk(name,pairs,tol,rows,v,label):
    bad=[]; n=0
    for r in rows:
        try:
            vals={k:r[1+v.index(k)] for k in pairs[0]}
        except ValueError: return
        if any(x=='' or isinstance(x,str) for x in vals.values()): continue
        got,want=pairs[1](vals); n+=1
        if want and abs(got-want)/abs(want)>tol: bad.append((r[0],round(got,4),round(want,4),f'{(got-want)/want*100:+.1f}%'))
    if n: print(f'{name:38s} {label:16s} n={n:4d} off>{tol*100:.1f}%: {len(bad):4d}', bad[:3])
for p in sorted(glob.glob(sys.argv[1]+'/structural/shapes/*/*.cruncha.md')+glob.glob(sys.argv[1]+'/mechanical/tables/pipe/*.cruncha.md')):
    m,T=load(p)
    if not T: continue
    v=[c['var'] for c in T['columns']]; rows=T['rows']; nm=m['id'].replace('structural.tables.','').replace('mechanical.tables.','')
    chk(nm,(('r_x','I_x','A'),lambda d:(d['r_x'],math.sqrt(d['I_x']/d['A']))),0.01,rows,v,'r_x=√(Ix/A)')
    chk(nm,(('r_y','I_y','A'),lambda d:(d['r_y'],math.sqrt(d['I_y']/d['A']))),0.012,rows,v,'r_y=√(Iy/A)')
    chk(nm,(('S_x','I_x','d'),lambda d:(d['S_x'],2*d['I_x']/d['d'])),0.012,rows,v,'S_x=2Ix/d') if 'aisc.w' in nm or 'aisc.s' == nm[-6:] or 'aisc.hp' in nm or 'aisc.c' in nm or 'aisc.m' in nm else None
    chk(nm,(('h_o','d','t_f'),lambda d:(d['h_o'],d['d']-d['t_f'])),0.01,rows,v,'h_o=d-t_f')
    chk(nm,(('λ_f','b_f','t_f'),lambda d:(d['λ_f'],d['b_f']/(2*d['t_f']))),0.015,rows,v,'λ_f=bf/2tf') if 'aisc.w' in nm else None
    chk(nm,(('W','A'),lambda d:(d['W'],d['A']*3.4)),0.03,rows,v,'W=3.4A (steel)') if 'aisc' in nm else None
    chk(nm,(('G','A'),lambda d:(d['G'],d['A']*0.785)),0.02,rows,v,'G=0.785A') if '.en.' in m['id'] else None
    chk(nm,(('W_(el,y)','I_y','h'),lambda d:(d['W_(el,y)'],2*d['I_y']/(d['h']/10))),0.012,rows,v,'Wel=2I/h') if '.en.' in m['id'] and nm[-2:] not in ('.l','lu') else None
    chk(nm,(('w','D','t'),lambda d:(d['w'],10.69*(d['D']-d['t'])*d['t'])),0.012,rows,v,'w=10.69(D-t)t') if T.get('unit')=='in' else None
    chk(nm,(('w','D','t'),lambda d:(d['w'],0.0246615*(d['D']-d['t'])*d['t'])),0.012,rows,v,'kg/m=.02466(D-t)t') if T.get('unit')=='mm' else None
    chk(nm,(('J','I_x'),lambda d:(d['J'],2*d['I_x'])),0.01,rows,v,'J=2I (round)') if 'Round' in nm or nm.endswith('aisc.pipe') else None
