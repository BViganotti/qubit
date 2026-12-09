OPENQASM 2.0;
include "qelib1.inc";

// Reset is measure-and-conditionally-flip: regardless of the noisy-looking
// intermediate state, the final measurement is always 0.
qreg q[1];
creg c[1];

x q[0];
reset q[0];
measure q[0] -> c[0];
