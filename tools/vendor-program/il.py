import sys, dnfile
from dncil.cil.body import CilMethodBody
from dncil.cil.error import MethodBodyFormatError
from dncil.clr.token import Token, StringToken, InvalidToken
from dncil.cil.body.reader import CilMethodBodyReaderBase
class R(CilMethodBodyReaderBase):
    def __init__(self, pe, row):
        self.pe = pe; self.offset = pe.get_offset_from_rva(row.Rva)
    def read(self, n):
        d = self.pe.get_data(self.pe.get_rva_from_offset(self.offset), n); self.offset += n; return d
    def tell(self): return self.offset
    def seek(self, o): self.offset = o; return o
pe = dnfile.dnPE(sys.argv[1]); want = sys.argv[2:]
tables = {1: 'TypeRef', 2: 'TypeDef', 4: 'Field', 6: 'MethodDef', 10: 'MemberRef', 43: 'MethodSpec'}
def name(tok):
    if isinstance(tok, StringToken):
        return repr(pe.net.user_strings.get(tok.rid).value)
    if isinstance(tok, Token):
        t = tables.get(tok.table)
        try:
            row = getattr(pe.net.mdtables, t).rows[tok.rid - 1]
            return f"{t}:{getattr(row, 'Name', getattr(row, 'TypeName', '?'))}"
        except Exception: return hex(tok.value)
    return str(tok)
for row in pe.net.mdtables.MethodDef:
    if not any(w.lower() in str(row.Name).lower() for w in want) or not row.Rva: continue
    try: body = CilMethodBody(R(pe, row))
    except MethodBodyFormatError as e: print(row.Name, 'ERR', e); continue
    print(f"\n=== {row.Name} ({len(body.instructions)} instr)")
    for ins in body.instructions:
        op = ins.operand
        print(f"  {ins.offset:04x} {ins.opcode.name:12} {name(op) if op is not None else ''}")
