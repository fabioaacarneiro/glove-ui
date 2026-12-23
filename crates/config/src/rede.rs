//! Rede pelo NetworkManager (`nmcli`): interfaces, redes Wi-Fi, conectar e
//! TCP/IP. Usado pelo painel Rede e pelo menu Wi-Fi da barra.

use crate::tr;
#[cfg(not(target_os = "freebsd"))]
use std::process::Command;

/// Campos de uma linha do `nmcli -t` (":" separa; "\:" e "\\" são escapes).
pub fn split_terse(line: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut esc = false;
    for c in line.chars() {
        if esc {
            out.last_mut().unwrap().push(c);
            esc = false;
        } else if c == '\\' {
            esc = true;
        } else if c == ':' {
            out.push(String::new());
        } else {
            out.last_mut().unwrap().push(c);
        }
    }
    out
}

#[cfg(not(target_os = "freebsd"))]
/// Consulta ao NetworkManager. Com limite de tempo: a barra de menu consulta da linha
/// principal do compositor, que não pode ficar presa num `nmcli` que não responde (a
/// busca de redes, a mais demorada, leva alguns segundos).
fn nmcli(args: &[&str]) -> Option<String> {
    nmcli_within(args, 5)
}

#[cfg(not(target_os = "freebsd"))]
fn nmcli_within(args: &[&str], secs: u64) -> Option<String> {
    let out = crate::comando::output_within(Command::new("nmcli").args(args), std::time::Duration::from_secs(secs))?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Iface {
    pub device: String,
    /// "wifi", "ethernet"…
    pub kind: String,
    /// "connected", "disconnected", "unavailable", "connecting (…)"…
    pub state: String,
    pub connection: String,
}

impl Iface {
    pub fn connected(&self) -> bool {
        self.state == "connected"
    }

    /// Nome para mostrar ("Wi-Fi", "Ethernet").
    pub fn label(&self) -> String {
        match self.kind.as_str() {
            "wifi" => "Wi-Fi".into(),
            "ethernet" => tr!("Ethernet").into(),
            "bt" => tr!("Bluetooth").into(),
            "gsm" | "cdma" => tr!("Celular").into(),
            k => k.to_string(),
        }
    }
}

pub fn parse_devices(text: &str) -> Vec<Iface> {
    text.lines()
        .map(split_terse)
        .filter(|f| f.len() >= 4)
        .map(|f| Iface { device: f[0].clone(), kind: f[1].clone(), state: f[2].clone(), connection: f[3].clone() })
        .filter(|i| matches!(i.kind.as_str(), "wifi" | "ethernet" | "gsm" | "cdma"))
        .collect()
}

#[cfg(not(target_os = "freebsd"))]
/// Interfaces de rede de verdade (sem loopback nem p2p). None = sem NetworkManager.
pub fn devices() -> Option<Vec<Iface>> {
    nmcli(&["-t", "-f", "DEVICE,TYPE,STATE,CONNECTION", "device"]).map(|t| parse_devices(&t))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Wifi {
    pub ssid: String,
    /// 0 a 100.
    pub signal: u8,
    pub secure: bool,
    pub in_use: bool,
}

/// Redes visíveis, sem nomes vazios nem repetidos (fica o sinal mais forte), da mais forte para a mais fraca.
pub fn parse_wifi(text: &str) -> Vec<Wifi> {
    let mut out: Vec<Wifi> = Vec::new();
    for f in text.lines().map(split_terse).filter(|f| f.len() >= 4) {
        let ssid = f[1].clone();
        if ssid.is_empty() {
            continue;
        }
        let w = Wifi { ssid, signal: f[2].parse().unwrap_or(0), secure: !f[3].trim().is_empty() && f[3] != "--", in_use: f[0] == "*" };
        match out.iter_mut().find(|o| o.ssid == w.ssid) {
            Some(o) => {
                o.in_use |= w.in_use;
                o.signal = o.signal.max(w.signal);
            }
            None => out.push(w),
        }
    }
    out.sort_by(|a, b| b.in_use.cmp(&a.in_use).then(b.signal.cmp(&a.signal)));
    out
}

#[cfg(not(target_os = "freebsd"))]
/// Redes Wi-Fi visíveis. `rescan` pede uma busca nova (mais lento).
pub fn wifi_list(rescan: bool) -> Vec<Wifi> {
    nmcli_within(&["-t", "-f", "IN-USE,SSID,SIGNAL,SECURITY", "device", "wifi", "list", "--rescan", if rescan { "yes" } else { "no" }], if rescan { 30 } else { 5 }).map(|t| parse_wifi(&t)).unwrap_or_default()
}

#[cfg(not(target_os = "freebsd"))]
pub fn wifi_enabled() -> Option<bool> {
    nmcli(&["radio", "wifi"]).map(|t| t.trim() == "enabled")
}

#[cfg(not(target_os = "freebsd"))]
pub fn set_wifi(on: bool) -> Result<(), String> {
    run(&["radio", "wifi", if on { "on" } else { "off" }])
}

#[cfg(not(target_os = "freebsd"))]
/// Nomes das conexões guardadas (para saber se uma rede já tem senha salva).
pub fn saved_connections() -> Vec<String> {
    nmcli(&["-t", "-f", "NAME", "connection", "show"]).map(|t| t.lines().map(|l| split_terse(l).remove(0)).collect()).unwrap_or_default()
}

#[cfg(not(target_os = "freebsd"))]
/// Roda o nmcli e devolve a mensagem de erro dele, em uma linha.
fn run(args: &[&str]) -> Result<(), String> {
    let out = Command::new("nmcli").args(args).output().map_err(|e| format!("Não foi possível usar o nmcli: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&out.stderr);
    Err(err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or(tr!("o NetworkManager recusou")).trim().trim_start_matches("Error: ").to_string())
}

#[cfg(not(target_os = "freebsd"))]
/// Conecta a uma rede (bloqueia até o NetworkManager responder: use numa thread).
pub fn connect(ssid: &str, password: Option<&str>) -> Result<(), String> {
    if password.is_none() && saved_connections().iter().any(|c| c == ssid) {
        return run(&["connection", "up", "id", ssid]);
    }
    match password {
        // The password goes in by the standard input (`--ask`), never on the command line:
        // there any user of the computer saw it (`ps`) while nmcli ran.
        Some(p) => run_asking(&["device", "wifi", "connect", ssid], p),
        None => run(&["device", "wifi", "connect", ssid]),
    }
}

#[cfg(not(target_os = "freebsd"))]
/// `nmcli --ask` with the answer (a password) written to its standard input.
fn run_asking(args: &[&str], answer: &str) -> Result<(), String> {
    use std::io::Write;
    use std::process::Stdio;
    let mut c = Command::new("nmcli")
        .arg("--ask")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Não foi possível usar o nmcli: {e}"))?;
    if let Some(mut i) = c.stdin.take() {
        let _ = writeln!(i, "{answer}");
    }
    let out = c.wait_with_output().map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&out.stderr);
    Err(err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or(tr!("o NetworkManager recusou")).trim().trim_start_matches("Error: ").to_string())
}

#[cfg(not(target_os = "freebsd"))]
pub fn disconnect(device: &str) -> Result<(), String> {
    run(&["device", "disconnect", device])
}

/// Endereços de uma interface (como o painel TCP/IP do 10.4).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IpInfo {
    pub hwaddr: String,
    /// "192.168.0.5/24"
    pub address: String,
    pub gateway: String,
    pub dns: Vec<String>,
    /// Configurado à mão (ipv4.method manual) em vez de DHCP.
    pub manual: bool,
}

pub fn parse_ip(text: &str) -> IpInfo {
    let mut info = IpInfo::default();
    for f in text.lines().map(split_terse).filter(|f| f.len() >= 2) {
        let v = f[1..].join(":");
        match f[0].split('[').next().unwrap_or("") {
            "GENERAL.HWADDR" => info.hwaddr = v,
            "IP4.ADDRESS" if info.address.is_empty() => info.address = v,
            "IP4.GATEWAY" => info.gateway = v,
            "IP4.DNS" => info.dns.push(v),
            _ => {}
        }
    }
    info
}

#[cfg(not(target_os = "freebsd"))]
pub fn ip_info(iface: &Iface) -> IpInfo {
    let mut info = nmcli(&["-t", "-f", "GENERAL.HWADDR,IP4.ADDRESS,IP4.GATEWAY,IP4.DNS", "device", "show", &iface.device]).map(|t| parse_ip(&t)).unwrap_or_default();
    if !iface.connection.is_empty() {
        info.manual = nmcli(&["-g", "ipv4.method", "connection", "show", &iface.connection]).is_some_and(|m| m.trim() == "manual");
    }
    info
}

#[cfg(not(target_os = "freebsd"))]
/// Muda o IPv4 da conexão: None = DHCP; Some((endereço/prefixo, roteador, DNS)) = manual.
/// Reativa a conexão para valer na hora.
pub fn set_ipv4(connection: &str, manual: Option<(&str, &str, &str)>) -> Result<(), String> {
    match manual {
        None => run(&["connection", "modify", connection, "ipv4.method", "auto", "ipv4.addresses", "", "ipv4.gateway", "", "ipv4.dns", ""])?,
        Some((addr, gw, dns)) => run(&["connection", "modify", connection, "ipv4.method", "manual", "ipv4.addresses", addr, "ipv4.gateway", gw, "ipv4.dns", dns])?,
    }
    run(&["connection", "up", "id", connection])
}

/// The interfaces as `ifconfig` shows them (BSD base): name, kind ("wifi" or
/// "ethernet"), state ("connected"…), connection (the Wi-Fi network), link address,
/// address and prefix.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IfconfigEntry {
    pub name: String,
    pub kind: String,
    pub state: String,
    pub ssid: String,
    pub ether: String,
    pub inet: String,
    pub prefix: u32,
}

pub fn parse_ifconfig(text: &str) -> Vec<IfconfigEntry> {
    let mut out: Vec<IfconfigEntry> = Vec::new();
    let mut status = String::new();
    let finish = |e: &mut IfconfigEntry, status: &str| {
        let linked = matches!(status, "active" | "associated");
        e.state = if linked && !e.inet.is_empty() {
            "connected".into()
        } else if linked {
            "connecting".into()
        } else if status == "no carrier" || status.is_empty() {
            "disconnected".into()
        } else {
            status.to_string()
        };
    };
    for l in text.lines() {
        if !l.starts_with(['\t', ' ']) {
            if let Some(e) = out.last_mut() {
                finish(e, &status);
            }
            status.clear();
            let name = l.split(':').next().unwrap_or("").to_string();
            out.push(IfconfigEntry { name, ..Default::default() });
            continue;
        }
        let Some(e) = out.last_mut() else { continue };
        let t = l.trim();
        let mut w = t.split_whitespace();
        match w.next() {
            Some("ether") => e.ether = w.next().unwrap_or("").to_string(),
            Some("inet") if e.inet.is_empty() => {
                e.inet = w.next().unwrap_or("").to_string();
                if let (Some("netmask"), Some(m)) = (w.next(), w.next()) {
                    e.prefix = u32::from_str_radix(m.trim_start_matches("0x"), 16).map(|m| m.count_ones()).unwrap_or(0);
                }
            }
            Some("ssid") => {
                // "ssid Minha Rede channel 6 (…) bssid …": the name ends before "channel".
                let rest = &t[5..];
                e.ssid = rest.split(" channel ").next().unwrap_or("").trim().trim_matches('"').to_string();
            }
            Some("media:") => {
                e.kind = if t.contains("802.11") { "wifi".into() } else if t.contains("Ethernet") { "ethernet".into() } else { String::new() };
            }
            Some("status:") => status = t["status:".len()..].trim().to_string(),
            _ => {}
        }
    }
    if let Some(e) = out.last_mut() {
        finish(e, &status);
    }
    out.retain(|e| !e.kind.is_empty() && !e.name.starts_with("lo"));
    out
}

/// The networks of `wpa_cli scan_results` (signal in dBm, made 0 to 100), the one in use
/// first, then the strongest.
pub fn parse_scan_results(text: &str, current: &str) -> Vec<Wifi> {
    let mut out: Vec<Wifi> = Vec::new();
    for l in text.lines() {
        let f: Vec<&str> = l.split('\t').collect();
        if f.len() < 5 || f[4].is_empty() {
            continue;
        }
        let dbm: i32 = f[2].trim().parse().unwrap_or(-100);
        let w = Wifi { ssid: f[4].to_string(), signal: ((dbm + 100) * 2).clamp(0, 100) as u8, secure: f[3].contains("WPA") || f[3].contains("WEP") || f[3].contains("RSN"), in_use: !current.is_empty() && f[4] == current };
        match out.iter_mut().find(|o| o.ssid == w.ssid) {
            Some(o) => o.signal = o.signal.max(w.signal),
            None => out.push(w),
        }
    }
    out.sort_by(|a, b| b.in_use.cmp(&a.in_use).then(b.signal.cmp(&a.signal)));
    out
}

/// A field of `wpa_cli status` ("wpa_state", "ssid"…).
pub fn wpa_status_field(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|l| l.strip_prefix(key).and_then(|r| r.strip_prefix('='))).map(|v| v.trim().to_string())
}

/// The saved networks of `wpa_cli list_networks`: (id, name).
pub fn parse_list_networks(text: &str) -> Vec<(String, String)> {
    text.lines().filter_map(|l| {
        let f: Vec<&str> = l.split('\t').collect();
        (f.len() >= 2 && f[0].chars().all(|c| c.is_ascii_digit()) && !f[0].is_empty()).then(|| (f[0].to_string(), f[1].to_string()))
    }).collect()
}

#[cfg(target_os = "freebsd")]
pub use bsd::*;

/// The network of the BSD base: the interfaces of ifconfig, Wi-Fi through wpa_supplicant
/// (wpa_cli, the group wheel may talk to it), addresses by DHCP from rc.conf (dhclient
/// starts when the link comes up). What needs root goes through the administrator password.
#[cfg(target_os = "freebsd")]
mod bsd {
    use super::*;
    use std::process::Command;

    fn output(cmd: &str, args: &[&str], secs: u64) -> Option<String> {
        let out = crate::comando::output_within(Command::new(cmd).args(args), std::time::Duration::from_secs(secs))?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    }

    fn entries() -> Vec<IfconfigEntry> {
        output("/sbin/ifconfig", &[], 3).map(|t| parse_ifconfig(&t)).unwrap_or_default()
    }

    fn wlan() -> Option<String> {
        entries().into_iter().find(|e| e.kind == "wifi").map(|e| e.name)
    }

    fn wpa(args: &[&str]) -> Option<String> {
        let w = wlan()?;
        let mut a = vec!["-i", w.as_str()];
        a.extend_from_slice(args);
        output("/usr/sbin/wpa_cli", &a, 5)
    }

    pub fn devices() -> Option<Vec<Iface>> {
        Some(entries().into_iter().map(|e| Iface { connection: if e.kind == "wifi" { e.ssid.clone() } else if e.state == "connected" { tr!("Ethernet").to_string() } else { String::new() }, device: e.name, kind: e.kind, state: e.state }).collect())
    }

    pub fn wifi_list(rescan: bool) -> Vec<Wifi> {
        if rescan {
            let _ = wpa(&["scan"]);
            std::thread::sleep(std::time::Duration::from_secs(3));
        }
        let current = wpa(&["status"]).and_then(|t| wpa_status_field(&t, "ssid")).unwrap_or_default();
        wpa(&["scan_results"]).map(|t| parse_scan_results(&t, &current)).unwrap_or_default()
    }

    pub fn wifi_enabled() -> Option<bool> {
        let state = wpa(&["status"]).and_then(|t| wpa_status_field(&t, "wpa_state"))?;
        Some(!matches!(state.as_str(), "DISCONNECTED" | "INTERFACE_DISABLED"))
    }

    pub fn set_wifi(on: bool) -> Result<(), String> {
        wpa(&[if on { "reconnect" } else { "disconnect" }]).map(|_| ()).ok_or_else(|| tr!("O Wi-Fi não respondeu.").to_string())
    }

    pub fn saved_connections() -> Vec<String> {
        wpa(&["list_networks"]).map(|t| parse_list_networks(&t).into_iter().map(|(_, n)| n).collect()).unwrap_or_default()
    }

    /// A value of wpa_supplicant's configuration, quoted as it wants text.
    fn quoted(s: &str) -> String {
        format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
    }

    pub fn connect(ssid: &str, password: Option<&str>) -> Result<(), String> {
        let saved = wpa(&["list_networks"]).map(|t| parse_list_networks(&t)).unwrap_or_default();
        let id = match (saved.iter().find(|(_, n)| n == ssid), password) {
            (Some((id, _)), None) => id.clone(),
            (found, _) => {
                let id = match found {
                    Some((id, _)) => id.clone(),
                    None => wpa(&["add_network"]).map(|t| t.trim().lines().last().unwrap_or("").to_string()).filter(|i| i.chars().all(|c| c.is_ascii_digit()) && !i.is_empty()).ok_or_else(|| tr!("O Wi-Fi não respondeu.").to_string())?,
                };
                wpa(&["set_network", &id, "ssid", &quoted(ssid)]).ok_or_else(|| tr!("O Wi-Fi não aceitou o nome da rede.").to_string())?;
                match password {
                    Some(p) => wpa(&["set_network", &id, "psk", &quoted(p)]).ok_or_else(|| tr!("O Wi-Fi não aceitou a senha (de 8 a 63 caracteres).").to_string())?,
                    None => wpa(&["set_network", &id, "key_mgmt", "NONE"]).unwrap_or_default(),
                };
                id
            }
        };
        wpa(&["select_network", &id]).ok_or_else(|| tr!("O Wi-Fi não respondeu.").to_string())?;
        let _ = wpa(&["save_config"]);
        // Up to 25 seconds for the network to accept (a wrong password never completes).
        for _ in 0..50 {
            std::thread::sleep(std::time::Duration::from_millis(500));
            if wpa(&["status"]).and_then(|t| wpa_status_field(&t, "wpa_state")).as_deref() == Some("COMPLETED") {
                return Ok(());
            }
        }
        Err(tr!("Não foi possível entrar na rede. Confira a senha.").into())
    }

    pub fn disconnect(device: &str) -> Result<(), String> {
        if entries().iter().any(|e| e.name == device && e.kind == "wifi") {
            return set_wifi(false);
        }
        as_root(&format!("/sbin/ifconfig {device} down"), &tr!("Desconectar da rede."))
    }

    pub fn ip_info(iface: &Iface) -> IpInfo {
        let Some(e) = entries().into_iter().find(|e| e.name == iface.device) else { return IpInfo::default() };
        let gateway = output("/sbin/route", &["-n", "get", "default"], 3).and_then(|t| t.lines().find_map(|l| l.trim().strip_prefix("gateway:").map(|g| g.trim().to_string()))).unwrap_or_default();
        let dns = std::fs::read_to_string("/etc/resolv.conf").unwrap_or_default().lines().filter_map(|l| l.strip_prefix("nameserver").map(|v| v.trim().to_string())).collect();
        let manual = output("/usr/sbin/sysrc", &["-n", &format!("ifconfig_{}", e.name)], 3).is_some_and(|v| v.contains("inet "));
        IpInfo { hwaddr: e.ether, address: if e.inet.is_empty() { String::new() } else { format!("{}/{}", e.inet, e.prefix) }, gateway, dns, manual }
    }

    /// The interface's addresses: None = DHCP; Some((address/prefix, router, DNS)) = by hand.
    /// `connection` is the interface (or the network name of a Wi-Fi one).
    pub fn set_ipv4(connection: &str, manual: Option<(&str, &str, &str)>) -> Result<(), String> {
        let all = entries();
        let e = all.iter().find(|e| e.name == connection || e.ssid == connection).ok_or_else(|| tr!("Interface não encontrada.").to_string())?;
        let wifi = if e.kind == "wifi" { "WPA " } else { "" };
        let ok = |s: &str| s.chars().all(|c| c.is_ascii_alphanumeric() || "./:".contains(c));
        let script = match manual {
            None => format!("sysrc ifconfig_{n}='{wifi}DHCP' && sysrc -x defaultrouter 2>/dev/null; service netif restart {n} && service routing restart", n = e.name),
            Some((addr, gw, dns)) => {
                if !ok(addr) || !ok(gw) || !dns.split([',', ' ']).all(ok) {
                    return Err(tr!("Endereço inválido.").into());
                }
                let ns: String = dns.split([',', ' ']).filter(|d| !d.is_empty()).map(|d| format!("nameserver {d}\\n")).collect();
                format!("sysrc ifconfig_{n}='{wifi}inet {addr}' defaultrouter='{gw}' && printf '{ns}' > /etc/resolv.conf && service netif restart {n} && service routing restart", n = e.name)
            }
        };
        as_root(&script, &tr!("Mudar os endereços da rede."))
    }

    /// Runs a shell line as root: straight with sudo when it needs no password (the live
    /// system), else with the administrator password asked by the Glove window.
    fn as_root(script: &str, what: &str) -> Result<(), String> {
        let ok = |o: std::process::Output| if o.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&o.stderr).lines().last().unwrap_or("").to_string()) };
        if Command::new("sudo").args(["-n", "true"]).output().is_ok_and(|o| o.status.success()) {
            return Command::new("sudo").args(["-n", "sh", "-c", script]).output().map_err(|e| e.to_string()).and_then(ok);
        }
        let mut p = crate::senha::Pedido::novo(what).ok_or_else(|| tr!("Sem a janela de senha.").to_string())?;
        let senha = loop {
            match p.resposta() {
                crate::senha::Resposta::Esperando => std::thread::sleep(std::time::Duration::from_millis(100)),
                crate::senha::Resposta::Senha(s) => break s,
                _ => return Err(tr!("Cancelado.").into()),
            }
        };
        let mut c = Command::new("sudo").args(["-S", "-p", "", "sh", "-c", script]).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped()).spawn().map_err(|e| e.to_string())?;
        if let Some(mut i) = c.stdin.take() {
            use std::io::Write;
            let _ = writeln!(i, "{senha}");
        }
        c.wait_with_output().map_err(|e| e.to_string()).and_then(ok)
    }
}

/// Máscara "255.255.255.0" a partir do prefixo 24.
pub fn mask(prefix: u32) -> String {
    let m: u32 = if prefix == 0 { 0 } else { u32::MAX << (32 - prefix.min(32)) };
    format!("{}.{}.{}.{}", m >> 24, (m >> 16) & 255, (m >> 8) & 255, m & 255)
}

/// Prefixo 24 a partir da máscara "255.255.255.0" (None se não for máscara válida).
pub fn prefix(mask: &str) -> Option<u32> {
    let parts: Vec<u8> = mask.split('.').map(|p| p.trim().parse().ok()).collect::<Option<_>>()?;
    if parts.len() != 4 {
        return None;
    }
    let m = u32::from_be_bytes([parts[0], parts[1], parts[2], parts[3]]);
    (m.leading_ones() + m.trailing_zeros() == 32 || m == 0).then(|| m.leading_ones())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn campos_com_escape() {
        assert_eq!(split_terse(r"D4\:17\:61:bt:disconnected:"), ["D4:17:61", "bt", "disconnected", ""]);
        assert_eq!(split_terse(r"a\\b:c"), [r"a\b", "c"]);
    }

    #[test]
    fn interfaces_e_redes() {
        let d = parse_devices("wlp1s0:wifi:connected:Casa\nlo:loopback:connected (externally):lo\np2p-dev-wlp1s0:wifi-p2p:disconnected:\n");
        assert_eq!(d.len(), 1);
        assert!(d[0].connected());
        assert_eq!(d[0].label(), "Wi-Fi");
        let w = parse_wifi(" :Casa:100:WPA2\n ::89:WPA2\n :Aberta:40:\n*:Casa:69:WPA2\n :Vizinho:77:WPA1 WPA2\n");
        assert_eq!(w.iter().map(|w| w.ssid.as_str()).collect::<Vec<_>>(), ["Casa", "Vizinho", "Aberta"]);
        assert!(w[0].in_use && w[0].signal == 100);
        assert!(!w[2].secure);
    }

    #[test]
    fn the_network_of_the_bsd_base() {
        let t = "em0: flags=1008843<UP,BROADCAST,RUNNING,SIMPLEX,MULTICAST,LOWER_UP> metric 0 mtu 1500\n\toptions=4e504bb<RXCSUM>\n\tether 52:54:00:12:34:56\n\tinet 10.0.2.15 netmask 0xffffff00 broadcast 10.0.2.255\n\tmedia: Ethernet autoselect (1000baseT <full-duplex>)\n\tstatus: active\nlo0: flags=1008049<UP,LOOPBACK,RUNNING,MULTICAST,LOWER_UP> metric 0 mtu 16384\n\tinet 127.0.0.1 netmask 0xff000000\n\tgroups: lo\nwlan0: flags=8843<UP,BROADCAST,RUNNING,SIMPLEX,MULTICAST> metric 0 mtu 1500\n\tether 00:11:22:33:44:55\n\tgroups: wlan\n\tssid Minha Casa channel 6 (2437 MHz 11g ht/20) bssid aa:bb:cc:dd:ee:ff\n\tmedia: IEEE 802.11 Wireless Ethernet MCS mode 11ng\n\tstatus: associated\n";
        let e = parse_ifconfig(t);
        assert_eq!(e.len(), 2);
        assert_eq!((e[0].kind.as_str(), e[0].state.as_str(), e[0].inet.as_str(), e[0].prefix), ("ethernet", "connected", "10.0.2.15", 24));
        assert_eq!((e[1].kind.as_str(), e[1].state.as_str(), e[1].ssid.as_str()), ("wifi", "connecting", "Minha Casa"));
        let scan = "bssid / frequency / signal level / flags / ssid\naa:bb\t2437\t-45\t[WPA2-PSK-CCMP][ESS]\tCasa\ncc:dd\t2412\t-80\t[ESS]\tAberta\nee:ff\t5180\t-60\t[WPA2-PSK-CCMP][ESS]\tCasa\n";
        let w = parse_scan_results(scan, "Casa");
        assert_eq!(w.iter().map(|w| w.ssid.as_str()).collect::<Vec<_>>(), ["Casa", "Aberta"]);
        assert!(w[0].in_use && w[0].secure && w[0].signal == 100);
        assert!(!w[1].secure && w[1].signal == 40);
        assert_eq!(wpa_status_field("bssid=aa\nssid=Casa\nwpa_state=COMPLETED\n", "wpa_state").as_deref(), Some("COMPLETED"));
        assert_eq!(parse_list_networks("network id / ssid / bssid / flags\n0\tCasa\tany\t[CURRENT]\n"), vec![("0".to_string(), "Casa".to_string())]);
    }

    #[test]
    fn enderecos() {
        let i = parse_ip("GENERAL.HWADDR:AA\\:BB\\:CC\nIP4.ADDRESS[1]:192.168.0.5/24\nIP4.GATEWAY:192.168.0.1\nIP4.DNS[1]:8.8.8.8\nIP4.DNS[2]:1.1.1.1\n");
        assert_eq!(i.hwaddr, "AA:BB:CC");
        assert_eq!(i.address, "192.168.0.5/24");
        assert_eq!(i.dns, ["8.8.8.8", "1.1.1.1"]);
        assert_eq!(mask(24), "255.255.255.0");
        assert_eq!(mask(20), "255.255.240.0");
        assert_eq!(prefix("255.255.255.0"), Some(24));
        assert_eq!(prefix("255.0.255.0"), None);
    }
}
