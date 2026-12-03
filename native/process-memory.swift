// Every process of this user, one per line, tab-separated:
//   pid  ppid  pgid  footprint-bytes  start-seconds  cwd  name
// The footprint is the figure `top` shows as MEM and Activity Monitor as Memory: it includes compressed
// memory, which resident size leaves out under memory pressure. Processes of other users are skipped.
// Built by `waifu install` (and on first use) into the helpers folder; `waifu run` and the app read it.
import Darwin

let me = getuid()
var count = proc_listallpids(nil, 0)
var pids = [pid_t](repeating: 0, count: Int(count) + 64)
count = proc_listallpids(&pids, Int32(pids.count * MemoryLayout<pid_t>.size))

var out = ""
out.reserveCapacity(Int(max(count, 0)) * 96)
for i in 0..<Int(max(count, 0)) {
    let pid = pids[i]
    if pid <= 0 { continue }
    var info = proc_bsdinfo()
    let got = proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, &info, Int32(MemoryLayout<proc_bsdinfo>.size))
    if got != Int32(MemoryLayout<proc_bsdinfo>.size) || info.pbi_uid != me { continue }
    var usage = rusage_info_v4()
    let footprint: UInt64 = withUnsafeMutablePointer(to: &usage) { ptr in
        ptr.withMemoryRebound(to: rusage_info_t?.self, capacity: 1) { raw in
            proc_pid_rusage(pid, RUSAGE_INFO_V4, raw) == 0 ? ptr.pointee.ri_phys_footprint : 0
        }
    }
    var paths = proc_vnodepathinfo()
    var cwd = ""
    if proc_pidinfo(pid, PROC_PIDVNODEPATHINFO, 0, &paths, Int32(MemoryLayout<proc_vnodepathinfo>.size)) > 0 {
        cwd = withUnsafeBytes(of: paths.pvi_cdir.vip_path) { raw in
            String(decoding: raw.prefix(while: { $0 != 0 }), as: UTF8.self)
        }
    }
    let name = withUnsafeBytes(of: info.pbi_comm) { raw in String(decoding: raw.prefix(while: { $0 != 0 }), as: UTF8.self) }
    out += "\(pid)\t\(info.pbi_ppid)\t\(info.pbi_pgid)\t\(footprint)\t\(info.pbi_start_tvsec)\t\(String(cwd.map { $0 == "\t" ? " " : $0 }))\t\(name)\n"
}
fputs(out, stdout)
