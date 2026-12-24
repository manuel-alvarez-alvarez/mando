// Read-only DDC/CI probe for Apple silicon: capabilities string and VCP reads.
#include <CoreFoundation/CoreFoundation.h>
#include <IOKit/IOKitLib.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
typedef CFTypeRef IOAVServiceRef;
extern IOAVServiceRef IOAVServiceCreateWithService(CFAllocatorRef, io_service_t);
extern IOReturn IOAVServiceReadI2C(IOAVServiceRef, uint32_t chip, uint32_t off, void *buf, uint32_t len);
extern IOReturn IOAVServiceWriteI2C(IOAVServiceRef, uint32_t chip, uint32_t off, void *buf, uint32_t len);

static IOAVServiceRef external(void) {
  io_iterator_t it; io_service_t s; IOAVServiceRef av = NULL;
  IOServiceGetMatchingServices(kIOMainPortDefault, IOServiceMatching("DCPAVServiceProxy"), &it);
  while ((s = IOIteratorNext(it))) {
    CFStringRef loc = IORegistryEntryCreateCFProperty(s, CFSTR("Location"), kCFAllocatorDefault, 0);
    if (loc && CFStringCompare(loc, CFSTR("External"), 0) == kCFCompareEqualTo && !av)
      av = IOAVServiceCreateWithService(kCFAllocatorDefault, s);
    if (loc) CFRelease(loc);
    IOObjectRelease(s);
  }
  return av;
}
static int xfer(IOAVServiceRef av, unsigned char *req, int n, unsigned char *rep, int rn) {
  unsigned char p[32]; unsigned char c = 0x6E ^ 0x51;
  memcpy(p, req, n); for (int i = 0; i < n; i++) c ^= p[i]; p[n] = c;
  for (int t = 0; t < 4; t++) {
    if (IOAVServiceWriteI2C(av, 0x37, 0x51, p, n + 1)) { usleep(50000); continue; }
    usleep(90000); memset(rep, 0, rn);
    if (IOAVServiceReadI2C(av, 0x37, 0x51, rep, rn) == 0 && rep[0] == 0x6E && (req[1] != 0x01 || (rep[2] == 0x02 && rep[4] == req[2]))) return 0;
    usleep(50000);
  }
  return -1;
}
int main(int argc, char **argv) {
  IOAVServiceRef av = external();
  if (!av) { puts("no external display service"); return 1; }
  if (argc > 1 && !strcmp(argv[1], "caps")) {
    int off = 0;
    for (;;) {
      unsigned char q[4] = {0x83, 0xF3, off >> 8, off & 0xFF}, r[40];
      if (xfer(av, q, 4, r, 38)) { puts("\n[read failed]"); return 2; }
      int len = (r[1] & 0x7F) - 3;
      if (r[2] != 0xE3 || len <= 0) break;
      fwrite(r + 5, 1, len, stdout); off += len;
      if (off > 4096) break;
    }
    puts(""); return 0;
  }
  if (argc == 5 && !strcmp(argv[1], "tpvget")) {
    unsigned char p[8] = {0x84, 0x01, strtol(argv[2],0,16), strtol(argv[3],0,16), strtol(argv[4],0,16)}, r[16];
    unsigned char c = 0x6E ^ 0x51; for (int i = 0; i < 5; i++) c ^= p[i]; p[5] = c;
    for (int t = 0; t < 3; t++) {
      IOReturn w = IOAVServiceWriteI2C(av, 0x37, 0x51, p, 6); usleep(120000); memset(r, 0, 16);
      IOReturn rd = IOAVServiceReadI2C(av, 0x37, 0x51, r, 12);
      printf("try %d w=%x r=%x reply:", t, w, rd); for (int i = 0; i < 12; i++) printf(" %02X", r[i]); puts("");
      usleep(150000);
    }
    return 0;
  }
  if (argc == 6 && !strcmp(argv[1], "tpvset")) {
    int v = (int)strtol(argv[5],0,16);
    unsigned char p[10] = {0x86, 0x03, strtol(argv[2],0,16), strtol(argv[3],0,16), strtol(argv[4],0,16), v >> 8, v & 0xFF};
    unsigned char c = 0x6E ^ 0x51; for (int i = 0; i < 7; i++) c ^= p[i]; p[7] = c;
    IOReturn w = IOAVServiceWriteI2C(av, 0x37, 0x51, p, 8); printf("write=%x\n", w); usleep(300000);
    return w != 0;
  }
  for (int i = 1; i < argc; i++) {
    int code = (int)strtol(argv[i], NULL, 16);
    unsigned char q[3] = {0x82, 0x01, code}, r[12];
    if (xfer(av, q, 3, r, 11)) { printf("%02X: no reply\n", code); continue; }
    printf("%02X: result=%d type=%d max=%d cur=%d\n", code, r[3], r[5], (r[6] << 8) | r[7], (r[8] << 8) | r[9]);
  }
  return 0;
}
