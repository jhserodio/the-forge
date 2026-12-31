#!/usr/bin/python3 -I
"""Simulated systemd-run, systemctl and journalctl for one user service."""
import json, os, shlex, signal, subprocess, sys, time, uuid

home = os.environ["HOME"]
unit, log = f"{home}/unit.json", f"{home}/unit.log"
args = sys.argv[1:]


def load():
    try:
        with open(unit) as f:
            u = json.load(f)
    except FileNotFoundError:
        return None
    # The supervisor removes the file when the service ends, like --collect.
    return u


name = os.path.basename(sys.argv[0])
with open(f"{home}/systemd-calls", "a") as f:
    f.write(" ".join([name, *args]) + "\n")

if name == "systemd-run":
    split = args.index("--")
    options, command = args[:split], args[split + 1:]
    if load():
        sys.exit("Unit the-forge.service was already loaded")
    posts = [o.split("=", 2)[2] for o in options if o.startswith("--property=ExecStopPost=")]
    invocation = uuid.uuid4().hex
    if os.fork():
        for _ in range(200):
            if load():
                sys.exit(0)
            time.sleep(0.01)
        sys.exit("service did not start")
    os.setsid()
    null = os.open(os.devnull, os.O_RDWR)
    for fd in (0, 1, 2):
        os.dup2(null, fd)
    with open(log, "a") as out:
        cwd = next((o.split("=", 1)[1] for o in options if o.startswith("--working-directory=")), None)
        child = subprocess.Popen(command, stdout=out, stderr=out, start_new_session=True, cwd=cwd)
    with open(unit + ".tmp", "w") as f:
        json.dump({"pid": child.pid, "invocation": invocation}, f)
    os.rename(unit + ".tmp", unit)
    code = child.wait()
    stopped = os.path.exists(f"{home}/unit.stopping")
    result = "success" if stopped or code == 0 else "exit-code"
    env = dict(os.environ, SERVICE_RESULT=result, EXIT_STATUS=str(code), INVOCATION_ID=invocation)
    for post in posts:
        # Split by systemd-run, then `$$` becomes `$` when it runs. `%` is not special.
        subprocess.run([w.replace("$$", "$") for w in shlex.split(post)], env=env)
    os.remove(unit)
elif name == "systemctl":
    assert args.pop(0) == "--user"
    if args[0] == "show" and "--property=Version" in args:
        print("259")
    elif args[0] == "show":
        u = load()
        print("ActiveState=" + ("active" if u else "inactive"))
        print("InvocationID=" + (u["invocation"] if u else ""))
        print("MainPID=" + str(u["pid"] if u else 0))
    elif args[0] == "stop":
        u = load()
        if u:
            open(f"{home}/unit.stopping", "w").close()
            os.killpg(u["pid"], signal.SIGTERM)
            while load():
                time.sleep(0.01)
            os.remove(f"{home}/unit.stopping")
    else:
        sys.exit(f"unexpected: {args}")
elif name == "journalctl":
    try:
        print(open(log).read(), end="")
    except FileNotFoundError:
        pass
