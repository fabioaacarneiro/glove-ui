//! Pendrives e discos externos: quais estão montados, Ejetar (desmonta as
//! partições e desliga o aparelho pelo udisksctl, sem root) e o registro dos
//! ejetados pelo Glove, para o aviso de "disco removido sem ejetar" só aparecer
//! quando o aparelho some sem ter sido ejetado. No FreeBSD, o `glove-media` (do pacote
//! glove) monta em /media/<usuário> e ejeta, pelo sudo sem senha.

use crate::tr;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mount {
    /// Nome mostrado (o da pasta de montagem: o rótulo do disco).
    pub name: String,
    pub path: PathBuf,
    /// Aparelho (ex.: "/dev/sdb1").
    pub dev: String,
}

/// Discos montados em /media/<usuário> ou /run/media/<usuário>.
pub fn removable_mounts() -> Vec<Mount> {
    let user = std::env::var("USER").unwrap_or_default();
    // Testes: GLOVE_MOUNTS_FILE aponta para uma lista no formato do /proc/mounts.
    if let Some(file) = std::env::var_os("GLOVE_MOUNTS_FILE") {
        return parse_mounts(&std::fs::read_to_string(file).unwrap_or_default(), &user);
    }
    #[cfg(target_os = "freebsd")]
    return parse_mounts(&bsd_mounts(), &user);
    #[allow(unreachable_code)]
    parse_mounts(&std::fs::read_to_string("/proc/mounts").unwrap_or_default(), &user)
}

/// FreeBSD: the mounts of the system (getmntinfo, without a process) in the format of
/// /proc/mounts (spaces as \040).
#[cfg(target_os = "freebsd")]
pub fn bsd_mounts() -> String {
    let mut list: *mut libc::statfs = std::ptr::null_mut();
    let n = unsafe { libc::getmntinfo(&mut list, libc::MNT_NOWAIT) };
    let mut out = String::new();
    for i in 0..n.max(0) as usize {
        let f = unsafe { &*list.add(i) };
        let s = |a: &[libc::c_char]| unsafe { std::ffi::CStr::from_ptr(a.as_ptr()) }.to_string_lossy().replace(' ', "\\040");
        out.push_str(&format!("{} {} {} rw 0 0\n", s(&f.f_mntfromname), s(&f.f_mntonname), s(&f.f_fstypename)));
    }
    out
}

/// FreeBSD: the helper of removable media, as root through `sudo -n`.
pub const BSD_MEDIA: &str = "/usr/local/libexec/glove-media";

/// FreeBSD: runs `glove-media ARGS`; Ok(stdout) or the reason.
pub fn bsd_media(args: &[&str]) -> Result<String, String> {
    let o = std::process::Command::new("sudo").arg("-n").arg(BSD_MEDIA).args(args).output().map_err(|e| e.to_string())?;
    if o.status.success() {
        return Ok(String::from_utf8_lossy(&o.stdout).trim().to_string());
    }
    let e = String::from_utf8_lossy(&o.stderr).into_owned();
    Err(if e.contains("password is required") || e.contains("not allowed") {
        tr!("Esta conta não pode montar discos (falta o grupo operator).").into()
    } else {
        e.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim().to_string()
    })
}

pub fn parse_mounts(text: &str, user: &str) -> Vec<Mount> {
    let prefixes = [format!("/media/{user}/"), format!("/run/media/{user}/")];
    let mut out: Vec<Mount> = Vec::new();
    for l in text.lines() {
        let mut f = l.split_whitespace();
        let (Some(dev), Some(mp)) = (f.next(), f.next()) else { continue };
        // Espaços vêm como \040 no /proc/mounts.
        let mp = mp.replace("\\040", " ");
        if prefixes.iter().any(|p| mp.starts_with(p.as_str())) {
            let path = PathBuf::from(&mp);
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if !out.iter().any(|m| m.path == path) {
                out.push(Mount { name, path, dev: dev.to_string() });
            }
        }
    }
    out
}

/// Pasta onde o gvfs mostra os servidores conectados (/run/user/<uid>/gvfs).
pub fn gvfs_dir() -> PathBuf {
    // O gvfs fica na pasta de sessão padrão do usuário (mesmo se XDG_RUNTIME_DIR for outra).
    let std = PathBuf::from(format!("/run/user/{}/gvfs", unsafe { libc::getuid() }));
    if std.exists() {
        return std;
    }
    std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("gvfs")
}

/// "smb-share:server=casa.local,share=fotos" → "fotos em casa.local".
pub fn server_name(dir_name: &str) -> String {
    let (scheme, rest) = dir_name.split_once(':').unwrap_or(("", dir_name));
    let get = |k: &str| rest.split(',').find_map(|kv| kv.strip_prefix(&format!("{k}="))).map(|v| v.replace("%20", " "));
    let host = get("host").or_else(|| get("server")).unwrap_or_else(|| rest.to_string());
    match get("share") {
        Some(share) => tr!("{} em {}", share, host),
        None if scheme.is_empty() => host,
        None => host,
    }
}

/// Servidores conectados (smb, sftp, ftp, webdav…), pelas pastas do gvfs.
/// `dev` = "gvfs:" + nome da pasta (o desconectar usa o caminho).
pub fn server_mounts() -> Vec<Mount> {
    let dir = gvfs_dir();
    let Ok(rd) = std::fs::read_dir(&dir) else { return Vec::new() };
    let mut v: Vec<Mount> = rd
        .flatten()
        .map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            Mount { name: server_name(&n), path: e.path(), dev: format!("gvfs:{n}") }
        })
        .collect();
    v.sort_by_key(|m| m.name.to_lowercase());
    v
}

/// Desconectar um servidor (gio mount -u).
pub fn disconnect(path: &Path) -> Result<(), String> {
    // O gio só reconhece a pasta do servidor dentro da pasta de sessão onde o gvfs está.
    let runtime = gvfs_dir().parent().map(Path::to_path_buf).unwrap_or_default();
    let o = std::process::Command::new("gio").args(["mount", "-u"]).arg(path).env("LC_ALL", "C").env("XDG_RUNTIME_DIR", runtime).output().map_err(|e| format!("Não foi possível usar o gio: {e}"))?;
    if o.status.success() {
        Ok(())
    } else {
        let e = String::from_utf8_lossy(&o.stderr);
        Err(if e.to_lowercase().contains("busy") { tr!("O servidor está em uso. Feche os arquivos abertos dele e tente de novo.").into() } else { e.trim().to_string() })
    }
}

/// Disco inteiro de uma partição ("/dev/sdb1" → "sdb"; "/dev/mmcblk0p1" → "mmcblk0").
fn parent_disk(dev: &str) -> String {
    let name = dev.trim_start_matches("/dev/");
    if cfg!(target_os = "freebsd") {
        return bsd_disk(name);
    }
    let sys = Path::new("/sys/class/block").join(name);
    if sys.join("partition").exists() {
        if let Ok(real) = std::fs::canonicalize(&sys) {
            if let Some(p) = real.parent().and_then(|p| p.file_name()) {
                return p.to_string_lossy().into_owned();
            }
        }
    }
    name.to_string()
}

fn ejected_file() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("glove-ejected")
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn quiet_file() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("glove-quiet")
}

/// Anota que o aparelho vai ser montado só por um instante (o Discos medindo o
/// espaço usado): a mesa não mostra o ícone nem abre a janela dele. Vale 1 minuto.
pub fn mark_quiet(dev: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(quiet_file()) {
        let _ = writeln!(f, "{dev}\t{}", now_secs());
    }
}

/// O aparelho está numa montagem silenciosa (anotada há menos de 1 minuto)?
pub fn is_quiet(dev: &str) -> bool {
    let now = now_secs();
    std::fs::read_to_string(quiet_file()).unwrap_or_default().lines().filter_map(|l| l.split_once('\t')).any(|(d, t)| d == dev && t.parse::<u64>().is_ok_and(|t| now.saturating_sub(t) < 60))
}

/// Anota que o Glove ejetou este aparelho (não é remoção sem ejetar). Vale 2 minutos.
pub fn mark_ejected(dev: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(ejected_file()) {
        let _ = writeln!(f, "{dev}\t{}", now_secs());
    }
}

/// O aparelho (ou o disco dele) foi ejetado pelo Glove há pouco? Limpa as anotações velhas.
pub fn take_ejected(dev: &str) -> bool {
    let p = ejected_file();
    let text = std::fs::read_to_string(&p).unwrap_or_default();
    let now = now_secs();
    let disk = parent_disk_name_only(dev);
    let fresh: Vec<(&str, u64)> = text
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .filter_map(|(d, t)| t.parse::<u64>().ok().map(|t| (d, t)))
        .filter(|(_, t)| now.saturating_sub(*t) < 120)
        .collect();
    let found = fresh.iter().any(|(d, _)| *d == dev || *d == disk);
    let rest: String = fresh.iter().map(|(d, t)| format!("{d}\t{t}\n")).collect();
    let _ = std::fs::write(&p, rest);
    found
}

/// FreeBSD: "da0p1", "da0s1a", "mmcsd0s1" → "da0", "mmcsd0".
pub fn bsd_disk(name: &str) -> String {
    let digits_end = |s: &str, from: usize| s[from..].find(|c: char| !c.is_ascii_digit()).map_or(s.len(), |k| from + k);
    let start = name.find(|c: char| c.is_ascii_digit()).unwrap_or(name.len());
    name[..digits_end(name, start)].to_string()
}

/// "/dev/sdb1" → "/dev/sdb" pelo nome (o aparelho já pode ter sumido do /sys).
fn parent_disk_name_only(dev: &str) -> String {
    let name = dev.trim_start_matches("/dev/");
    let base = if cfg!(target_os = "freebsd") {
        return format!("/dev/{}", bsd_disk(name));
    } else if name.starts_with("mmcblk") || name.starts_with("nvme") {
        name.rsplit_once('p').map(|(a, b)| if b.chars().all(|c| c.is_ascii_digit()) && !b.is_empty() { a } else { name }).unwrap_or(name)
    } else {
        name.trim_end_matches(|c: char| c.is_ascii_digit())
    };
    format!("/dev/{base}")
}

/// A disk (or a partition of one) with a filesystem that nobody mounted: a second
/// internal disk, a Windows partition, a USB disk the user ejected. The sidebars list it
/// under the mounted ones; a click mounts it (`mount_volume`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unmounted {
    /// The label, or the size ("Disco de 500 GB") when it has none.
    pub name: String,
    /// The device (e.g. "/dev/sda1").
    pub dev: String,
}

/// The filesystems a click can mount (the ones udisks mounts without extra tools).
const MOUNTABLE: [&str; 9] = ["ext2", "ext3", "ext4", "btrfs", "xfs", "vfat", "exfat", "ntfs", "f2fs"];

/// Partitions that belong to a system and not to the user: the EFI partition (GPT and
/// MBR), the Windows recovery and reserved ones, the BIOS boot one.
const SYSTEM_PARTTYPES: [&str; 5] = ["c12a7328-f81f-11d2-ba4b-00a0c93ec93b", "0xef", "de94bba4-06d1-4d40-a16a-bfd50179d6ac", "e3c9e316-0b5c-4db8-817d-f92df00215ae", "21686148-6449-6e6f-744e-656564454649"];

/// The disks and partitions that could be mounted and are not (Linux: lsblk).
pub fn unmounted_volumes() -> Vec<Unmounted> {
    if cfg!(target_os = "freebsd") {
        return Vec::new();
    }
    let Ok(o) = std::process::Command::new("lsblk").args(["-J", "-b", "-o", "PATH,SIZE,FSTYPE,LABEL,MOUNTPOINTS,TYPE,PARTTYPE"]).output() else { return Vec::new() };
    parse_lsblk(&String::from_utf8_lossy(&o.stdout))
}

pub fn parse_lsblk(json: &str) -> Vec<Unmounted> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else { return Vec::new() };
    let mut out = Vec::new();
    for d in v["blockdevices"].as_array().into_iter().flatten() {
        let s = |k: &str| d[k].as_str().unwrap_or("").to_string();
        let fstype = s("fstype");
        let mounted = d["mountpoints"].as_array().is_some_and(|m| m.iter().any(|p| p.is_string()));
        let kind = s("type");
        if mounted || !MOUNTABLE.contains(&fstype.as_str()) || !(kind == "part" || kind == "disk") || SYSTEM_PARTTYPES.contains(&s("parttype").to_lowercase().as_str()) {
            continue;
        }
        let label = s("label");
        let name = if label.trim().is_empty() { tr!("Disco de {}", size_text(d["size"].as_u64().unwrap_or(0))) } else { label };
        out.push(Unmounted { name, dev: s("path") });
    }
    out
}

/// "500 GB", "64 GB", "1,5 TB" (the size printed on the box: powers of 1000).
fn size_text(bytes: u64) -> String {
    let gb = bytes as f64 / 1e9;
    if gb >= 1000.0 {
        format!("{:.1} TB", gb / 1000.0).replace(".0 ", " ").replace('.', ",")
    } else {
        format!("{:.0} GB", gb.max(1.0))
    }
}

/// Mounts `dev` (in /media/<user>, by udisks: an internal disk asks the admin password)
/// and gives where; or the reason, for the user.
pub fn mount_volume(dev: &str) -> Result<PathBuf, String> {
    let o = std::process::Command::new("udisksctl").args(["mount", "-b", dev]).env("LC_ALL", "C").output().map_err(|e| tr!("Não foi possível usar o udisksctl: {}", e))?;
    let out = String::from_utf8_lossy(&o.stdout);
    // "Mounted /dev/sda1 at /media/fabio/DISCO"
    if o.status.success()
        && let Some((_, at)) = out.trim().split_once(" at ")
    {
        return Ok(PathBuf::from(at.trim_end_matches('.')));
    }
    let e = String::from_utf8_lossy(&o.stderr);
    if e.contains("NotAuthorized") || e.contains("not authorized") {
        return Err(tr!("A permissão de administrador não foi dada.").into());
    }
    Err(e.lines().rev().find(|l| !l.trim().is_empty()).map(|l| l.rsplit_once(": ").map_or(l, |(_, m)| m).trim().to_string()).unwrap_or_default())
}

/// Ejetar o disco montado em `mount`: desmonta todas as partições dele e desliga
/// o aparelho. Devolve o nome do disco (para a mensagem) ou o motivo da falha.
pub fn eject(mount: &Path) -> Result<String, String> {
    // Servidor conectado: desconectar.
    if mount.starts_with(gvfs_dir()) {
        let name = mount.file_name().map(|n| server_name(&n.to_string_lossy())).unwrap_or_default();
        return disconnect(mount).map(|_| name);
    }
    let all = removable_mounts();
    let Some(m) = all.iter().find(|m| m.path == mount) else { return Err(tr!("Este disco não está montado.").into()) };
    let disk = parent_disk(&m.dev);
    let parts: Vec<&Mount> = all.iter().filter(|x| parent_disk(&x.dev) == disk).collect();
    mark_ejected(&format!("/dev/{disk}"));
    if cfg!(target_os = "freebsd") {
        for p in &parts {
            mark_ejected(&p.dev);
        }
        return bsd_media(&["eject", &disk]).map(|_| m.name.clone()).map_err(|e| {
            if e.contains("busy") {
                tr!("O disco “{}” está em uso. Feche os arquivos e os apps que usam o disco e tente de novo.", m.name)
            } else {
                tr!("Não foi possível ejetar “{}”: {}", m.name, e)
            }
        });
    }
    for p in &parts {
        mark_ejected(&p.dev);
        let o = std::process::Command::new("udisksctl").args(["unmount", "-b", &p.dev]).output().map_err(|e| format!("Não foi possível usar o udisksctl: {e}"))?;
        if !o.status.success() {
            let e = String::from_utf8_lossy(&o.stderr).to_lowercase();
            return Err(if e.contains("busy") || e.contains("ocupado") {
                tr!("O disco “{}” está em uso. Feche os arquivos e os apps que usam o disco e tente de novo.", m.name)
            } else if e.contains("notauthorized") {
                tr!("O sistema pediu permissão de administrador e ela não foi dada.").into()
            } else {
                tr!("Não foi possível ejetar “{}”: {}", m.name, e.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim())
            });
        }
    }
    // Desligar o aparelho (cartões SD e alguns discos não deixam: já estão desmontados, basta).
    let _ = std::process::Command::new("udisksctl").args(["power-off", "-b", &format!("/dev/{disk}")]).output();
    Ok(m.name.clone())
}

#[cfg(test)]
mod tests {
    #[test]
    fn unmounted_lists_the_users_disks_only() {
        let j = r#"{"blockdevices":[
          {"path":"/dev/sda","size":500106780160,"fstype":null,"label":null,"mountpoints":[],"type":"disk","parttype":null},
          {"path":"/dev/sda1","size":500104691712,"fstype":"vfat","label":"DISCO DE DA","mountpoints":[],"type":"part","parttype":"ebd0a0a2-b9e5-4433-87c0-68b6b72699c7"},
          {"path":"/dev/sdb1","size":64000000000,"fstype":"ext4","label":null,"mountpoints":[null],"type":"part","parttype":"0x83"},
          {"path":"/dev/nvme0n1p1","size":536870912,"fstype":"vfat","label":"EFI","mountpoints":[],"type":"part","parttype":"C12A7328-F81F-11D2-BA4B-00A0C93EC93B"},
          {"path":"/dev/nvme0n1p2","size":255000000000,"fstype":"ext4","label":"Glove","mountpoints":["/"],"type":"part","parttype":"0x83"},
          {"path":"/dev/nvme0n1p3","size":8000000000,"fstype":"swap","label":null,"mountpoints":[],"type":"part","parttype":"0x82"},
          {"path":"/dev/loop0","size":8000000,"fstype":"squashfs","label":null,"mountpoints":[],"type":"loop","parttype":null}]}"#;
        let v = parse_lsblk(j);
        assert_eq!(v.iter().map(|u| (u.name.as_str(), u.dev.as_str())).collect::<Vec<_>>(), [("DISCO DE DA", "/dev/sda1"), ("Disco de 64 GB", "/dev/sdb1")]);
    }

    use super::*;

    #[test]
    fn discos_do_freebsd() {
        assert_eq!(bsd_disk("da0p1"), "da0");
        assert_eq!(bsd_disk("da12s1a"), "da12");
        assert_eq!(bsd_disk("mmcsd0s1"), "mmcsd0");
        assert_eq!(bsd_disk("cd0"), "cd0");
    }

    #[test]
    fn pendrives() {
        let m = "/dev/sda1 / ext4 rw 0 0\n/dev/sdb1 /media/ana/MEU\\040PEN vfat rw 0 0\n/dev/sdc1 /run/media/ana/Fotos exfat rw 0 0\n/dev/sdd1 /media/beto/X vfat rw 0 0\n";
        let v = parse_mounts(m, "ana");
        assert_eq!(v.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["MEU PEN", "Fotos"]);
        assert_eq!(v[0].dev, "/dev/sdb1");
    }

    #[test]
    fn nome_do_servidor() {
        assert_eq!(server_name("smb-share:server=casa.local,share=fotos"), crate::tr!("{} em {}", "fotos", "casa.local"));
        assert_eq!(server_name("sftp:host=192.168.0.9,user=ana"), "192.168.0.9");
        assert_eq!(server_name("ftp:host=ftp.exemplo.org"), "ftp.exemplo.org");
    }

    #[test]
    fn disco_da_particao() {
        assert_eq!(parent_disk_name_only("/dev/sdb1"), "/dev/sdb");
        assert_eq!(parent_disk_name_only("/dev/mmcblk0p2"), "/dev/mmcblk0");
        assert_eq!(parent_disk_name_only("/dev/nvme0n1p3"), "/dev/nvme0n1");
    }
}
