# Prints one method by its row number, with resolved names; hides the noise of the control-flow scrambler.
import sys, dnfile
from dncil.cil.body import CilMethodBody
from dncil.cil.body.reader import CilMethodBodyReaderBase
from dncil.clr.token import Token, StringToken
class R(CilMethodBodyReaderBase):
    def __init__(self, pe, row): self.pe = pe; self.offset = pe.get_offset_from_rva(row.Rva)
    def read(self, n):
        d = self.pe.get_data(self.pe.get_rva_from_offset(self.offset), n); self.offset += n; return d
    def tell(self): return self.offset
    def seek(self, o): self.offset = o; return o
pe = dnfile.dnPE(sys.argv[1]); t = pe.net.mdtables
raw = '--raw' in sys.argv
ids = [int(a) for a in sys.argv[2:] if a.isdigit()]
owner = {}
for td in t.TypeDef.rows:
    for m in (td.MethodList or []): owner[m.row_index] = str(td.TypeName)
    for f in (td.FieldList or []): owner[('f', f.row_index)] = str(td.TypeName)
def name(tok):
    if isinstance(tok, StringToken): return repr(pe.net.user_strings.get(tok.rid).value)
    if isinstance(tok, Token):
        try:
            if tok.table == 6: return f"{owner.get(tok.rid,'?')}::{t.MethodDef.rows[tok.rid-1].Name}#{tok.rid}"
            if tok.table == 4: return f"{owner.get(('f',tok.rid),'?')}.{t.Field.rows[tok.rid-1].Name}"
            if tok.table == 10:
                r = t.MemberRef.rows[tok.rid-1]; c = r.Class.row
                return f"{getattr(c,'TypeName',getattr(c,'Name','?'))}::{r.Name}"
            if tok.table == 1: return f"T:{t.TypeRef.rows[tok.rid-1].TypeName}"
            if tok.table == 2: return f"T:{t.TypeDef.rows[tok.rid-1].TypeName}"
            if tok.table == 43:
                m = t.MethodSpec.rows[tok.rid-1].Method.row
                return f"spec:{m.Name}"
            if tok.table == 27: return "typespec"
        except Exception as e: return f"tok{tok.table}:{tok.rid}"
        return f"tok{tok.table}:{tok.rid}"
    return str(tok)
for i in ids:
    row = t.MethodDef.rows[i-1]; body = CilMethodBody(R(pe, row)); ins = body.instructions
    print(f"\n=== #{i} {owner.get(i)}::{row.Name} ({len(ins)} instr)")
    k = 0
    while k < len(ins):
        a = ins[k]; n = a.opcode.name
        nx = ins[k+1].opcode.name if k+1 < len(ins) else ''
        if not raw:
            if n.startswith('ldc.i4') and (nx.startswith('br') or nx == 'switch' or (nx.startswith('stloc') and k+2 < len(ins) and ins[k+2].opcode.name.startswith('br'))): k += 1; continue
            if n in ('nop','switch','br','br.s','leave','leave.s','endfinally','pop') : k += 1; continue
            if n.startswith('ldloc') and nx == 'switch': k += 1; continue
            if n.startswith('stloc') and k and ins[k-1].opcode.name.startswith('ldc.i4') and nx.startswith(('br','ldloc')) and k+2 < len(ins) and ins[k+2].opcode.name == 'switch': k += 1; continue
        op = a.operand
        print(f"  {a.offset:04x} {n:10} {name(op) if op is not None else ''}")
        k += 1
