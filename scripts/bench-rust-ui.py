#!/usr/bin/env python3
"""Comparable native UI workloads. No live sessions, prompts or settings are touched.

Build release + selftest, then run on the desktop. Use --binary to compare a saved build.
CPU seconds and peak RSS cover the entire process (including startup); render timings
measure element construction, not presentation FPS. Light GPU timing comes from Metal
completion; --features hub-profile adds native draw/presentation histograms.
"""
import argparse
import importlib.util
import json
from pathlib import Path
import re
import sys

sys.dont_write_bytecode = True

module = importlib.util.spec_from_file_location("smoke", Path(__file__).with_name("smoke-hearth.py"))
smoke = importlib.util.module_from_spec(module)
module.loader.exec_module(smoke)
CASES = {
    "biome-identities": dict(count=18, combat="working", hearth=False, ambient=True, particles=True, particle_density=200,
        lighting={"preset":"night","max_lights":128},
        biomes={"/hearth-smoke/project-0":"desert", "/hearth-smoke/project-1":"volcano", "/hearth-smoke/project-2":"clockwork_garden"},
        args=["--window","1600x1000","--zoom","0.6","--pan-demo","x","--mail-demo"]),
    "swamp-busy": dict(count=18, combat="working", hearth=False, ambient=True, particles=True, particle_density=200,
        biomes={f"/hearth-smoke/project-{i}":"poison_swamp" for i in range(3)},
        args=["--window","1600x1000","--zoom","0.6","--mail-demo"]),
    "hearth-sanctuary": dict(count=6, lighting={"preset":"night"}, scenery=True, args=["--window","1600x1000","--zoom","0.85"]),
    "hearth-sanctuary-pan": dict(count=6, lighting={"preset":"night"}, args=["--window","1600x1000","--zoom","0.85","--pan-demo","x"]),
    "chat-1000": dict(count=1, chat_history=1000, args=["--terminal", "tH0", "--tab", "chat"]),
    "hub-crowded": dict(count=18, combat="working", hearth=False, args=["--focus-project", "project-0", "--zoom", "1"]),
    "hub-pan": dict(count=6, hearth=False, args=["--zoom", "0.65", "--pan-demo", "x"]),
    "journal": dict(count=3, journal="mixed", args=["--panel", "quests", "--window", "1440x960"]),
    "hub-effects": dict(count=48, combat="working", hearth=False, particles=True, particle_density=400,
        lighting={"preset":"night","max_lights":128},
        biomes={f"/hearth-smoke/project-{i}":"crystal_cavern" for i in range(3)},
        args=["--window","1600x1000","--zoom","0.45","--mail-demo"]),
    "hub-effects-pan": dict(count=36, combat="working", hearth=False, particles=True, particle_density=400,
        lighting={"preset":"night","max_lights":128},
        args=["--window","1600x1000","--zoom","0.55","--pan-demo","x","--mail-demo"]),
    # (`--established`: the islands are there from the start, not materialising for eight seconds.)
    # The size the Hub should stay smooth at: a hundred companions over a dozen projects, two
    # thirds of them at work. Seen whole (the camera fits the field), and close up on one island.
    "hub-hundred": dict(count=100, project_count=12, combat="working", hearth=False, args=["--established","--window","1600x1000"]),
    "hub-hundred-close": dict(count=100, project_count=12, combat="working", hearth=False,
        args=["--established","--window","1600x1000","--focus-project","project-0","--zoom","1"]),
    # The same field while the camera moves in every frame.
    "hub-hundred-pan": dict(count=100, project_count=12, combat="working", hearth=False,
        args=["--established","--window","1600x1000","--zoom","0.5","--glide","pan"]),
    "hub-hundred-zoom": dict(count=100, project_count=12, combat="working", hearth=False,
        args=["--established","--window","1600x1000","--zoom","0.5","--glide","zoom"]),
    "hub-hundred-idle": dict(count=100, project_count=12, idle=True, expected=0, hearth=False, args=["--established","--window","1600x1000"]),
    "hub-resize": dict(count=36,idle=True,expected=0,hearth=False,particles=True,particle_density=400,
        population_cycle=[(3,3),(6,36),(8,3),(10,36)],lighting={"preset":"night","max_lights":128},
        args=["--window","1600x1000","--zoom","0.55"]),
}

for event in ["moon", "silver", "aurora"]:
    CASES["sky-event-"+event] = dict(CASES["hub-effects-pan"], record_world=True,
        env={"WAIFU_TEST_SKY":"52", "WAIFU_TEST_SKY_EVENT":event+":52", "WAIFU_TEST_WEATHER":"event"})

if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cases", nargs="*")
    parser.add_argument("--binary", type=Path)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--seconds", type=float, default=15)
    parser.add_argument("--sample", action="store_true", help="Collect a macOS CPU sample instead of process timing")
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    results = {}
    for name in options.cases or CASES:
        if name not in CASES:
            parser.error(f"Unknown workload: {name}")
        spec = dict(CASES[name], seconds=options.seconds, profile=not options.sample, sample=options.sample)
        result = smoke.run(name, spec, options.output, options.binary)
        times = {key: float(value) for key, value in re.findall(r"^(real|user|sys)\s+(\d+\.\d+)", result.stderr, re.M)}
        rss = re.search(r"(\d+)\s+maximum resident set size", result.stderr)
        if times:
            times["cpu_seconds"] = round(times.get("user", 0) + times.get("sys", 0), 3)
        if rss:
            times["peak_rss_mb"] = round(int(rss[1]) / 1024**2, 1)
        hub = re.search(r"^hub: (.+)$", result.stdout, re.M)
        if hub:
            fields = dict(re.findall(r"(\w+)=([\d.]+)(?=\s|$)", hub[1]))
            for key in ("lights", "particles", "sprites", "field_renders", "hearth_renders", "hearth_ground_renders", "world_preparations", "light_allocs", "light_reused"):
                if key in fields:
                    times[key] = int(fields[key])
            if "light_gpu_avg_us" in fields:
                times["lighting_gpu_mean_ms"] = int(fields["light_gpu_avg_us"]) / 1000
            if "world_preparations" in fields and not spec.get("population_cycle"):
                assert int(fields["world_preparations"]) < 12, "Unchanged world rebuilt during animation"
        for metric, n, p50, p95, p99 in re.findall(r"frame-profile: (\w+) n=(\d+) p50_ms=([\d.]+) p95_ms=([\d.]+) p99_ms=([\d.]+)", result.stdout):
            times[metric] = dict(samples=int(n), p50_ms=float(p50), p95_ms=float(p95), p99_ms=float(p99))
        results[name] = times
        print(name, json.dumps(times), flush=True)
    (options.output / "metrics.json").write_text(json.dumps(results, indent=2) + "\n")
