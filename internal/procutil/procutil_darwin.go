//go:build darwin

package procutil

import (
	"bytes"
	"encoding/binary"
	"errors"
	"fmt"

	"golang.org/x/sys/unix"
)

// szomb is SZOMB from <sys/proc.h>: the p_stat value of a process that
// has exited and awaits reaping. The other values (SIDL 1, SRUN 2, SSLEEP
// 3, SSTOP 4) all describe a process that is still alive in the sense the
// guard cares about. golang.org/x/sys/unix does not export the constant.
const szomb = 5

// query reads the process's kinfo_proc through the kern.proc.pid sysctl —
// the same table `ps` reads, readable for any pid by any user, no root
// needed (measured: pid 1's entry is returned to uid 501).
//
// For a pid the kernel does not know the sysctl returns zero bytes, which
// golang.org/x/sys reports as EIO (measured for a reaped child and for a
// bogus pid); that is errGone here. p_starttime is a struct timeval set at
// fork, so two processes started within one second carry different
// microsecond values (measured: .958667 and .961267 in the same second).
func query(pid int) (state, error) {
	kp, err := unix.SysctlKinfoProc("kern.proc.pid", pid)
	if err != nil {
		if errors.Is(err, unix.EIO) || errors.Is(err, unix.ESRCH) || errors.Is(err, unix.ENOENT) {
			return state{}, errGone
		}
		return state{}, fmt.Errorf("procutil: sysctl kern.proc.pid %d: %w", pid, err)
	}
	if int(kp.Proc.P_pid) != pid {
		return state{}, fmt.Errorf("procutil: sysctl kern.proc.pid %d answered for pid %d", pid, kp.Proc.P_pid)
	}
	tv := kp.Proc.P_starttime
	return state{
		command: unix.ByteSliceToString(kp.Proc.P_comm[:]),
		parent:  int(kp.Eproc.Ppid),
		zombie:  kp.Proc.P_stat == szomb,
		token:   fmt.Sprintf("%d.%06d", tv.Sec, tv.Usec),
	}, nil
}

// Space names where a process number means what it means here: this run of
// this machine. It is "" when that cannot be told.
func Space() string {
	id, err := unix.Sysctl("kern.bootsessionuuid")
	if err != nil {
		return ""
	}
	return id
}

// queryArgs reads the kern.procargs2 sysctl: the argument count as a
// native int32, the executable's path, padding zeros, then each argument
// ended by a zero. The kernel puts the environment behind them in the same
// buffer, and nothing here looks for it. An empty first argument cannot be
// told from the padding: the list then starts one later and ends with the
// environment's first string.
func queryArgs(pid int) ([]string, error) {
	data, err := unix.SysctlRaw("kern.procargs2", pid)
	if err != nil {
		return nil, err
	}
	if len(data) < 4 {
		return nil, errArgs
	}
	count := binary.NativeEndian.Uint32(data)
	_, rest, ok := bytes.Cut(data[4:], []byte{0})
	if !ok {
		return nil, errArgs
	}
	rest = bytes.TrimLeft(rest, "\x00")
	var args []string
	for range count {
		arg, after, ok := bytes.Cut(rest, []byte{0})
		if !ok {
			return nil, errArgs
		}
		args, rest = append(args, string(arg)), after
	}
	return args, nil
}
