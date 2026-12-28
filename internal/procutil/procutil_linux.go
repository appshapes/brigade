//go:build linux

package procutil

import (
	"errors"
	"fmt"
	"io/fs"
	"os"
	"strconv"
	"strings"
	"syscall"
)

// query reads /proc/<pid>/stat. The file is world-readable by default
// (hidepid mounts are the exception, and they surface as EACCES, which is
// returned as an error rather than guessed around). A pid the kernel does
// not know has no /proc directory, so ENOENT is errGone; a process that
// has exited but not been reaped still has one, with state Z — the E0-5
// case this package exists for. The start token is field 22, the start
// time in clock ticks since boot, taken as the decimal string the kernel
// printed and never parsed into a number: it is compared byte for byte
// and nothing else. A tick is 10 ms (CLK_TCK 100), so a pid reused within
// the same tick as its predecessor started is undetectable here — far
// finer than the 1 s of `ps -o lstart=` E0-5 measured, and with the
// kernel's default pid_max of 4194304 a reuse inside one tick is not a
// realistic event; darwin's microsecond token is finer still.
func query(pid int) (state, error) {
	data, err := os.ReadFile("/proc/" + strconv.Itoa(pid) + "/stat")
	if err != nil {
		// ENOENT: the kernel no longer knows the pid. ESRCH: the /proc
		// directory still exists for an instant after the task is gone
		// (the open succeeds, the read answers "no such process") — seen
		// on the Ubuntu runner in CI run 33755617278, right after a
		// reaped sleeper. Both mean gone; anything else (EACCES under a
		// hidepid mount, EIO) is an error the caller sees.
		if errors.Is(err, fs.ErrNotExist) || errors.Is(err, syscall.ESRCH) {
			return state{}, errGone
		}
		return state{}, fmt.Errorf("procutil: read /proc/%d/stat: %w", pid, err)
	}
	st, err := parseProcStat(data)
	if err != nil {
		return state{}, fmt.Errorf("procutil: /proc/%d/stat: %w", pid, err)
	}
	if st.pid != pid {
		return state{}, fmt.Errorf("procutil: /proc/%d/stat names pid %d", pid, st.pid)
	}
	return state{
		parent:  st.parent,
		command: st.command,
		zombie:  st.state == 'Z',
		token:   st.startTicks,
	}, nil
}

// Space names where a process number means what it means here: this run of
// this machine, and the pid namespace, which is a container's own. It is ""
// when that cannot be told.
func Space() string {
	boot, err := os.ReadFile("/proc/sys/kernel/random/boot_id")
	if err != nil {
		return ""
	}
	ns, err := os.Readlink("/proc/self/ns/pid")
	if err != nil {
		return ""
	}
	return strings.TrimSpace(string(boot)) + " " + ns
}

// queryArgs reads /proc/<pid>/cmdline: each argument ended by a zero.
func queryArgs(pid int) ([]string, error) {
	data, err := os.ReadFile("/proc/" + strconv.Itoa(pid) + "/cmdline")
	if err != nil {
		return nil, err
	}
	if len(data) == 0 {
		return nil, errArgs
	}
	return strings.Split(strings.TrimSuffix(string(data), "\x00"), "\x00"), nil
}
