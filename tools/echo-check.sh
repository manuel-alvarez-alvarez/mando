#!/bin/bash
D=$1; shift
val(){ $D tpvget E2 A0 $1 | tail -1 | awk '{print $(NF-5) $(NF-4) "/" $(NF-3) $(NF-2)}'; }
for c in "$@"; do val 51 >/dev/null; x1=$(val $c); val 54 >/dev/null; x2=$(val $c); flag=""; [ "$x1" != "$x2" ] && flag="  <-- ECHO"; echo "$c after51=$x1 after54=$x2$flag"; done
