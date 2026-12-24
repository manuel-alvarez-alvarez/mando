import sys, json, struct, os
src, dst = sys.argv[1], sys.argv[2]
f = open(src, 'rb'); hdr = f.read(16)
hsize = struct.unpack('<I', hdr[4:8])[0]; jlen = struct.unpack('<I', hdr[12:16])[0]
tree = json.loads(f.read(jlen)); base = 8 + hsize
n = 0
def walk(node, path):
    global n
    for name, e in node['files'].items():
        if '/' in name or name in ('..', '.'): continue
        p = os.path.join(path, name)
        if 'files' in e: os.makedirs(p, exist_ok=True); walk(e, p)
        elif 'offset' in e and not e.get('unpacked'):
            f.seek(base + int(e['offset'])); open(p, 'wb').write(f.read(e['size'])); n += 1
os.makedirs(dst, exist_ok=True); walk(tree, dst); print('files', n)
