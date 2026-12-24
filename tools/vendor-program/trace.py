# Follows a method of the scrambled libraries in the order it runs.
# The scrambler turns a method into blocks behind one `switch`; each block ends
# with the number of the next one. This walks the blocks from the entry: the
# number for a `switch` is the last constant loaded. A branch on a field of
# <Module> is a fake one: the fields are constants, set once in one method,
# and this computes them. A real branch ends a block; each block is printed
# once, with the labels of the blocks it goes to.
import sys, dnfile
from dncil.cil.body import CilMethodBody
from dncil.cil.body.reader import CilMethodBodyReaderBase
from dncil.clr.token import Token, StringToken
sys.setrecursionlimit(10000)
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
            if tok.table == 43: return f"spec:{t.MethodSpec.rows[tok.rid-1].Method.row.Name}"
        except Exception: pass
        return f"tok{tok.table}:{tok.rid}"
    return str(tok)
import os
FLIP = not os.environ.get('NOFLIP')
def flags():
    """The value of each field of <Module> that a fake branch tests: constants set once."""
    out = {}
    ARITH = {'add': lambda a, b: a + b, 'sub': lambda a, b: a - b, 'xor': lambda a, b: a ^ b, 'mul': lambda a, b: a * b,
             'shl': lambda a, b: a << (b & 31), 'shr': lambda a, b: (a if a < 2**31 else a - 2**32) >> (b & 31), 'shr.un': lambda a, b: a >> (b & 31),
             'and': lambda a, b: a & b, 'or': lambda a, b: a | b}
    for row in t.MethodDef.rows:
        if not row.Rva: continue
        try: ins = CilMethodBody(R(pe, row)).instructions
        except Exception: continue
        if sum(1 for a in ins if a.opcode.name == 'stsfld' and '<Module>' in name(a.operand)) < 20: continue
        for k, a in enumerate(ins):
            if a.opcode.name != 'stsfld' or '<Module>' not in name(a.operand): continue
            j = k
            while j and (ins[j-1].opcode.name.startswith('ldc.i4') or ins[j-1].opcode.name in ARITH or ins[j-1].opcode.name in ('neg', 'not')): j -= 1
            st = []
            for b in ins[j:k]:
                n = b.opcode.name
                if n.startswith('ldc.i4'): st.append((CONST[n] if n in CONST else b.operand) & 0xFFFFFFFF)
                elif n == 'neg': st.append((-st.pop()) & 0xFFFFFFFF)
                elif n == 'not': st.append((~st.pop()) & 0xFFFFFFFF)
                else: y = st.pop(); x = st.pop(); st.append(ARITH[n](x, y) & 0xFFFFFFFF)
            out[name(a.operand)] = st[-1]
    return out
CONST = {'ldc.i4.m1': -1, **{f'ldc.i4.{i}': i for i in range(9)}}
def run(mid):
    row = t.MethodDef.rows[mid-1]; ins = CilMethodBody(R(pe, row)).instructions
    at = {a.offset: k for k, a in enumerate(ins)}
    print(f"\n=== #{mid} {owner.get(mid)}::{row.Name}")
    def const(a):
        n = a.opcode.name
        if n in CONST: return CONST[n]
        if n in ('ldc.i4', 'ldc.i4.s'): return a.operand
    def fake(k):  # a branch on a field of <Module>
        p = ins[k-1]
        return p.opcode.name == 'ldsfld' and '<Module>' in name(p.operand)
    def noise(k):
        a = ins[k]; n = a.opcode.name; nx = ins[k+1].opcode.name if k+1 < len(ins) else ''
        if n in ('nop', 'switch', 'br', 'br.s', 'pop'): return True
        if n == 'ldsfld' and '<Module>' in name(a.operand): return True
        if const(a) is not None and (nx in ('br', 'br.s', 'switch', 'pop') or (nx == 'ldsfld' and '<Module>' in name(ins[k+1].operand)) or (nx.startswith('stloc') and k+2 < len(ins) and ins[k+2].opcode.name in ('br', 'br.s', 'ldloc', 'ldloc.s', 'ldloc.0', 'ldloc.1', 'ldloc.2', 'ldloc.3'))): return True
        if n.startswith('stloc') and k and const(ins[k-1]) is not None and nx in ('br', 'br.s') : return True
        if n.startswith('stloc') and nx.startswith('ldloc') and k+2 < len(ins) and ins[k+2].opcode.name == 'switch': return True
        if n.startswith('ldloc') and nx == 'switch': return True
        return False
    # Blocks: each is printed once with a label, and ends with the labels it goes to.
    def settle(k, last):
        """The next instruction that does something, past jumps, switches and fake branches."""
        hops = 0
        while k < len(ins) and hops < 500:
            hops += 1
            a = ins[k]; n = a.opcode.name; c = const(a)
            if n in ('br', 'br.s', 'leave', 'leave.s'): k = at[a.operand]; continue
            if n == 'switch':
                if last is None or not (0 <= last < len(a.operand)): k += 1
                else: k = at[a.operand[last]]
                continue
            if n.startswith(('brtrue', 'brfalse')) and fake(k):
                k = at[a.operand] if (n.startswith('brtrue') == bool(FLAGS[name(ins[k-1].operand)])) else k + 1; continue
            if noise(k):
                if c is not None: last = c
                k += 1; continue
            return k, last
        return None, last
    labels = {}; todo = []
    def label(k):
        if k is None: return 'end'
        if k not in labels: labels[k] = f"B{len(labels)}"; todo.append(k)
        return labels[k]
    start, _ = settle(0, None); label(start)
    starts = set()
    while todo:
        k = todo.pop(0); last = None
        print(f"{labels[k]}:")
        first = True
        while True:
            k, last = settle(k, last)
            if k is None: print('    -> end'); break
            if not first and k in labels: print(f"    -> {labels[k]}"); break
            first = False
            a = ins[k]; n = a.opcode.name; c = const(a)
            if c is not None: last = c
            if n in ('ret', 'throw', 'rethrow'): print(f"    {n}"); break
            if n.startswith('b') and n not in ('box', 'break') and a.operand in at:
                yes, _ = settle(at[a.operand], last); no, _ = settle(k + 1, last)
                print(f"    {n} -> {label(yes)} else -> {label(no)}"); break
            op = a.operand
            print(f"    {a.offset:05x} {n:10} {name(op) if op is not None else ''}"[:130])
            k += 1
FLAGS = flags()
if '--flags' in sys.argv: print(len(FLAGS), sorted(set(FLAGS.values()))[:20])
for a in sys.argv[2:]:
    if a.isdigit(): run(int(a))
