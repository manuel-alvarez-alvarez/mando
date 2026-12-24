import sys, dnfile
from dncil.cil.body import CilMethodBody
from dncil.cil.body.reader import CilMethodBodyReaderBase
from dncil.clr.token import Token
class R(CilMethodBodyReaderBase):
    def __init__(self, pe, row): self.pe = pe; self.offset = pe.get_offset_from_rva(row.Rva)
    def read(self, n):
        d = self.pe.get_data(self.pe.get_rva_from_offset(self.offset), n); self.offset += n; return d
    def tell(self): return self.offset
    def seek(self, o): self.offset = o; return o
pe = dnfile.dnPE(sys.argv[1]); t = pe.net.mdtables; wants = [w.lower() for w in sys.argv[2:]]
md = t.MethodDef.rows
# owner type of each method
owner = {}
for td in t.TypeDef.rows:
    for m in (td.MethodList or []):
        owner[m.row_index] = f"{td.TypeNamespace}.{td.TypeName}"
bodies = {}
for i, row in enumerate(md, 1):
    if not row.Rva: continue
    try: bodies[i] = CilMethodBody(R(pe, row))
    except Exception: pass
def callees(i):
    out = []
    for ins in bodies[i].instructions:
        if ins.opcode.name in ('call', 'callvirt', 'newobj', 'ldftn') and isinstance(ins.operand, Token) and ins.operand.table == 6:
            out.append(ins.operand.rid)
    return out
target = {r.MemberForwarded.row_index for r in t.ImplMap.rows if any(w in str(r.ImportName).lower() for w in wants)}
print('targets:', sorted((str(md[i-1].Name)) for i in target))
level = target
for depth in range(1, 4):
    nxt = {i for i in bodies if any(c in level for c in callees(i))} - target
    print(f'-- callers depth {depth}:')
    for i in sorted(nxt):
        consts = sorted({ins.operand for ins in bodies[i].instructions if ins.opcode.name.startswith('ldc.i4') and isinstance(ins.operand, int) and 16 <= ins.operand <= 0xFFFF})
        small = [hex(c) for c in consts][:24]
        print(f'   {owner.get(i,"?")} :: {md[i-1].Name}  ({len(bodies[i].instructions)} instr) consts {small}')
    level = nxt
    if not nxt: break
