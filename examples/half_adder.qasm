OPENQASM 2.0;
include "qelib1.inc";

// One-bit half adder for 1 + 1: q[2] is sum (0), q[3] is carry (1).
qreg q[4];
creg c[2];

x q[0];
x q[1];
cx q[0], q[2];
cx q[1], q[2];
ccx q[0], q[1], q[3];
measure q[2] -> c[0];
measure q[3] -> c[1];
