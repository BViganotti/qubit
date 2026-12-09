OPENQASM 2.0;
include "qelib1.inc";

// Continuous single-qubit rotations. Inspect the amplitudes and shot
// histogram to see the resulting Bloch direction.
qreg q[1];
creg c[1];

rx(pi/3) q[0];
ry(pi/5) q[0];
rz(pi/7) q[0];
measure q[0] -> c[0];
