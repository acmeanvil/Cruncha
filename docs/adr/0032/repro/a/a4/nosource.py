# templates none of whose worked examples names a published example, problem, table or figure
import sys,tomllib,glob,re
root=sys.argv[1]; out=[]; n=0
pat=re.compile(r'Example|Ex\.|Problem|Table|Fig\.|Figure|verified|Sample|Case \d|case \d|Design Example|Eq\.',re.I)
for p in sorted(glob.glob(root+'/**/*.cruncha.md',recursive=True)):
    m=tomllib.loads(open(p,encoding='utf-8').read().split('+++',2)[1])
    if 'table' in m: continue
    n+=1
    srcs=[c.get('source','') for c in m.get('tests',[])]
    if not any(pat.search(s) for s in srcs): out.append((p.replace(root+'/',''),len(srcs),srcs[0][:90] if srcs else ''))
print(len(out),'of',n,'templates have no worked example that names a published example/problem/table/figure')
for o in out: print(' ',o[0].split('/')[-1].replace('.cruncha.md',''),'|',o[1],'|',o[2])
