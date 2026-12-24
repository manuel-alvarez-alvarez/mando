# Lists the codes that the methods of a library ask for by number:
# the constant loaded just before a call of DataOSD::GetAttributeInfo or of a wrapper of it.
import sys, dnfile, collections
from dncil.cil.body import CilMethodBody
from dncil.cil.body.reader import CilMethodBodyReaderBase
from dncil.clr.token import Token
class R(CilMethodBodyReaderBase):
    def __init__(self, pe, row): self.pe = pe; self.offset = pe.get_offset_from_rva(row.Rva)
    def read(self, n):
        d = self.pe.get_data(self.pe.get_rva_from_offset(self.offset), n); self.offset += n; return d
    def tell(self): return self.offset
    def seek(self, o): self.offset = o; return o
pe = dnfile.dnPE(sys.argv[1]); t = pe.net.mdtables
owner = {}
for td in t.TypeDef.rows:
    for m in (td.MethodList or []): owner[m.row_index] = str(td.TypeName)
def callee(a):
    op = a.operand
    if not isinstance(op, Token): return None
    if op.table == 10: return str(t.MemberRef.rows[op.rid-1].Name)
    if op.table == 6: return op.rid
bodies = {}
for i, row in enumerate(t.MethodDef.rows, 1):
    if row.Rva:
        try: bodies[i] = CilMethodBody(R(pe, row)).instructions
        except Exception: pass
wrap = {i for i, ins in bodies.items() if len(ins) <= 8 and any(callee(a) == 'GetAttributeInfo' for a in ins)}
CONST = {'ldc.i4.m1': -1, **{f'ldc.i4.{i}': i for i in range(9)}}
out = collections.defaultdict(set)
for i, ins in bodies.items():
    if i in wrap: continue
    for k, a in enumerate(ins):
        c = callee(a)
        if (c == 'GetAttributeInfo' or c in wrap) and k:
            p = ins[k-1]; n = p.opcode.name
            v = CONST.get(n, p.operand if n in ('ldc.i4', 'ldc.i4.s') else None)
            if v is not None: out[v].add(f"{owner.get(i)}::{t.MethodDef.rows[i-1].Name}#{i}")
for v in sorted(out): print(f"{v:#08x}", sorted(out[v])[:6])
