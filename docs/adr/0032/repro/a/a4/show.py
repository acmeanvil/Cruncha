# compact view of templates: tests + code fences (+ short prose)
import sys,re
for p in sys.argv[1:]:
    t=open(p,encoding='utf-8').read()
    print("=====",p.split('/')[-1])
    parts=t.split('+++',2)
    fm=parts[1]; body=parts[2]
    for l in fm.splitlines():
        if l.startswith(('title','inputs =','outputs','locator','work','name','expect','tolerance','checks','[[tests')) :
            print(l[:400])
        elif l.startswith('source'):
            print(l[:170])
        elif l.startswith('inputs'):
            print(l[:400])
    infence=False
    for l in body.splitlines():
        if l.startswith('```'):
            infence=not infence
            if infence: print('  --',l[3:][:200])
            continue
        if infence: print('   ',l)
        elif l.strip() and '-p' in sys.argv[0:0]: print(l[:160])
