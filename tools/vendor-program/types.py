import sys, dnfile
pe = dnfile.dnPE(sys.argv[1]); pat = sys.argv[2].lower() if len(sys.argv) > 2 else ''
td = pe.net.mdtables.TypeDef
for i, t in enumerate(td.rows):
    ns, name = str(t.TypeNamespace), str(t.TypeName)
    methods = [str(m.row.Name) for m in t.MethodList] if t.MethodList else []
    full = f"{ns}.{name}"
    if pat in full.lower() or any(pat in m.lower() for m in methods):
        readable = [m for m in methods if m.isidentifier() and not any(c.isdigit() for c in m[:3]) and len(m) < 40]
        print(full, '::', ', '.join(readable[:40]))
