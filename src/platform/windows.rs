use std::ffi::c_void;
use std::mem::size_of;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, ERROR_SUCCESS};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    ConvertInterfaceLuidToGuid, DNS_INTERFACE_SETTINGS, DNS_INTERFACE_SETTINGS_VERSION1,
    DNS_SETTING_IPV6, DNS_SETTING_NAMESERVER, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_MULTICAST,
    GetAdaptersAddresses, IF_TYPE_SOFTWARE_LOOPBACK, IP_ADAPTER_ADDRESSES_LH,
    IP_ADAPTER_DNS_SERVER_ADDRESS_XP, SetInterfaceDnsSettings,
};
use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows_sys::Win32::Networking::WinSock::{
    AF_INET, AF_INET6, AF_UNSPEC, IN_ADDR, IN6_ADDR, SOCKADDR, SOCKADDR_IN, SOCKADDR_IN6,
};
use windows_sys::core::GUID;

use super::Adapter;

pub fn list_adapters() -> Result<Vec<Adapter>, String> {
    let mut storage = vec![0_u8; 16 * 1024];
    let first = loop {
        let mut required_size = u32::try_from(storage.len())
            .map_err(|_| "Windows returned an invalid adapter buffer size".to_owned())?;
        // 安全性：该缓冲区可写且由分配器正确对齐；Windows 写入链式网卡记录期间缓冲区保持有效。
        let result = unsafe {
            GetAdaptersAddresses(
                u32::from(AF_UNSPEC),
                GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST,
                null::<c_void>(),
                storage.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>(),
                &raw mut required_size,
            )
        };

        if result == ERROR_SUCCESS {
            break storage.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        }
        if result != ERROR_BUFFER_OVERFLOW {
            return Err(format!(
                "Windows could not enumerate network adapters (error {result})"
            ));
        }
        storage.resize(required_size as usize, 0);
    };

    let mut adapters = Vec::new();
    let mut current = first;
    // 安全性：current 指向 GetAdaptersAddresses 成功返回的缓冲区；链式记录及其指针在循环结束前有效。
    unsafe {
        while !current.is_null() {
            let record = &*current;
            if record.OperStatus == IfOperStatusUp && record.IfType != IF_TYPE_SOFTWARE_LOOPBACK {
                let name = wide_to_string(record.FriendlyName);
                if !name.is_empty() {
                    let mut guid = GUID::default();
                    let guid_result =
                        ConvertInterfaceLuidToGuid(&raw const record.Luid, &raw mut guid);
                    if guid_result == ERROR_SUCCESS {
                        adapters.push(Adapter {
                            id: format_guid(guid),
                            name,
                            dns: read_dns_servers(record.FirstDnsServerAddress),
                        });
                    }
                }
            }

            current = record.Next;
        }
    }

    adapters.sort_by_key(|adapter| adapter.name.to_lowercase());
    Ok(adapters)
}

pub fn set_dns(adapter: &Adapter, servers: &[IpAddr]) -> Result<(), String> {
    if servers.is_empty() {
        return Err("Choose at least one DNS server".to_owned());
    }

    let interface = parse_guid(&adapter.id)
        .ok_or_else(|| "The selected network adapter identifier is invalid".to_owned())?;
    let ipv4 = join_family(servers, true);
    let ipv6 = join_family(servers, false);

    apply_family(interface, &ipv4, false)?;
    apply_family(interface, &ipv6, true)?;
    Ok(())
}

pub fn use_dhcp(adapter: &Adapter) -> Result<(), String> {
    let interface = parse_guid(&adapter.id)
        .ok_or_else(|| "The selected network adapter identifier is invalid".to_owned())?;
    apply_family(interface, &[], false)?;
    apply_family(interface, &[], true)?;
    Ok(())
}

fn apply_family(interface: GUID, servers: &[String], ipv6: bool) -> Result<(), String> {
    let joined = servers.join(" ");
    let mut wide: Vec<u16> = joined.encode_utf16().collect();
    wide.push(0);

    let settings = DNS_INTERFACE_SETTINGS {
        Version: DNS_INTERFACE_SETTINGS_VERSION1,
        Flags: u64::from(DNS_SETTING_NAMESERVER)
            | if ipv6 { u64::from(DNS_SETTING_IPV6) } else { 0 },
        NameServer: if servers.is_empty() {
            null_mut()
        } else {
            wide.as_mut_ptr()
        },
        ..DNS_INTERFACE_SETTINGS::default()
    };

    // 安全性：settings 已完整初始化为版本 1 结构，NameServer 指针在同步 API 调用期间有效。
    let result = unsafe { SetInterfaceDnsSettings(interface, &raw const settings) };
    if result == ERROR_SUCCESS {
        Ok(())
    } else {
        let family = if ipv6 { "IPv6" } else { "IPv4" };
        Err(format!(
            "Windows could not update {family} DNS (error {result})"
        ))
    }
}

fn join_family(servers: &[IpAddr], ipv4: bool) -> Vec<String> {
    servers
        .iter()
        .filter(|address| address.is_ipv4() == ipv4)
        .map(ToString::to_string)
        .collect()
}

unsafe fn read_dns_servers(mut current: *mut IP_ADAPTER_DNS_SERVER_ADDRESS_XP) -> String {
    let mut servers = Vec::new();
    while !current.is_null() {
        // 安全性：网卡记录及 DNS 链表由当前系统缓冲区持有。
        let record = unsafe { &*current };
        // 安全性：套接字地址是 Windows 持有的指针，并附带明确的结构长度。
        if let Some(address) = unsafe {
            socket_address_to_ip(record.Address.lpSockaddr, record.Address.iSockaddrLength)
        } {
            servers.push(address.to_string());
        }
        current = record.Next;
    }
    if servers.is_empty() {
        "Managed by Windows".to_owned()
    } else {
        servers.join("  ·  ")
    }
}

unsafe fn socket_address_to_ip(address: *mut SOCKADDR, length: i32) -> Option<IpAddr> {
    let length = usize::try_from(length).ok()?;
    if address.is_null() || length < size_of::<SOCKADDR>() {
        return None;
    }

    // 安全性：address 非空，且长度至少包含通用 SOCKADDR 头部。
    let family = unsafe { (*address).sa_family };
    match family {
        AF_INET if length >= size_of::<SOCKADDR_IN>() => {
            // 安全性：记录的套接字地址长度足以容纳 SOCKADDR_IN。
            let address = unsafe { address.cast::<SOCKADDR_IN>().read_unaligned() };
            Some(IpAddr::V4(ipv4_from_windows(address.sin_addr)))
        }
        AF_INET6 if length >= size_of::<SOCKADDR_IN6>() => {
            // 安全性：记录的套接字地址长度足以容纳 SOCKADDR_IN6。
            let address = unsafe { address.cast::<SOCKADDR_IN6>().read_unaligned() };
            Some(IpAddr::V6(ipv6_from_windows(address.sin6_addr)))
        }
        _ => None,
    }
}

fn ipv4_from_windows(address: IN_ADDR) -> Ipv4Addr {
    // 安全性：S_addr 是 IN_ADDR 联合体 IPv4 字段的有效视图。
    let value = unsafe { address.S_un.S_addr };
    Ipv4Addr::from(value.to_ne_bytes())
}

fn ipv6_from_windows(address: IN6_ADDR) -> Ipv6Addr {
    // 安全性：Byte 是 IN6_ADDR 联合体的 16 字节视图。
    let bytes = unsafe { address.u.Byte };
    Ipv6Addr::from(bytes)
}

unsafe fn wide_to_string(pointer: *const u16) -> String {
    if pointer.is_null() {
        return String::new();
    }

    let mut length = 0;
    // 安全性：Windows 在网卡缓冲区中返回以 NUL 结尾的 UTF-16 字符串。
    while unsafe { *pointer.add(length) } != 0 {
        length += 1;
    }
    // 安全性：前面的扫描已定位 NUL 终止符，因此切片只覆盖该字符串。
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(pointer, length) })
}

fn format_guid(guid: GUID) -> String {
    format!(
        "{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        guid.data1,
        guid.data2,
        guid.data3,
        guid.data4[0],
        guid.data4[1],
        guid.data4[2],
        guid.data4[3],
        guid.data4[4],
        guid.data4[5],
        guid.data4[6],
        guid.data4[7]
    )
}

fn parse_guid(value: &str) -> Option<GUID> {
    let mut parts = value.split('-');
    let data1 = u32::from_str_radix(parts.next()?, 16).ok()?;
    let data2 = u16::from_str_radix(parts.next()?, 16).ok()?;
    let data3 = u16::from_str_radix(parts.next()?, 16).ok()?;
    let fourth = parts.next()?;
    let fifth = parts.next()?;
    if fourth.len() != 4 || fifth.len() != 12 || parts.next().is_some() {
        return None;
    }

    let mut tail = [0_u8; 8];
    tail[0] = u8::from_str_radix(&fourth[0..2], 16).ok()?;
    tail[1] = u8::from_str_radix(&fourth[2..4], 16).ok()?;
    for (index, item) in tail[2..].iter_mut().enumerate() {
        *item = u8::from_str_radix(&fifth[index * 2..index * 2 + 2], 16).ok()?;
    }

    Some(GUID {
        data1,
        data2,
        data3,
        data4: tail,
    })
}
