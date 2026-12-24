import sys, dnfile, struct
pe = dnfile.dnPE(sys.argv[1])
md = pe.net.mdtables
consts = {}
for c in md.Constant.rows:
    p = c.Parent
    try:
        if p.table.name == 'Field':
            consts[p.row_index] = (c.Type, bytes(c.Value.value if hasattr(c.Value,'value') else c.Value))
    except Exception as e: pass
fmt = {2:'<?',4:'<b',5:'<B',6:'<h',7:'<H',8:'<i',9:'<I',10:'<q',11:'<Q'}
fields = md.Field.rows
tds = md.TypeDef.rows
for i, t in enumerate(tds):
    ext = t.Extends
    try: en = str(ext.row.TypeName)
    except Exception: en = ''
    if en != 'Enum': continue
    out = []
    for f in t.FieldList:
        idx = f.row_index
        if idx in consts:
            ty, raw = consts[idx]
            try: v = struct.unpack(fmt[ty], raw[:struct.calcsize(fmt[ty])])[0]
            except Exception: v = raw.hex()
            out.append((str(f.row.Name), v))
    print(f"## {t.TypeNamespace}.{t.TypeName}")
    for n, v in out: print(f"  {v:#06x} {n}" if isinstance(v,int) and v>=0 else f"  {v} {n}")
