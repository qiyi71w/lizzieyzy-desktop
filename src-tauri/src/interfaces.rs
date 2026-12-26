//! Enumerate native interface addresses in OS order. No native pointer escapes the snapshot.
use std::mem::offset_of;
use std::net::IpAddr;

#[derive(Debug)]
pub(crate) struct InterfaceAddress {
    pub name: String,
    pub up: bool,
    pub loopback: bool,
    pub ip: IpAddr,
}

pub(crate) enum Families {
    All,
    Ipv4,
}

#[cfg(unix)]
use libc::{sa_family_t as Family, sockaddr as Addr, sockaddr_in as V4Addr, sockaddr_in6 as V6Addr, AF_INET, AF_INET6};
#[cfg(windows)]
use windows::Win32::Networking::WinSock::{
    AF_INET, AF_INET6, SOCKADDR as Addr, SOCKADDR_IN as V4Addr, SOCKADDR_IN6 as V6Addr,
};
#[cfg(windows)]
type Family = u16;

#[cfg(unix)]
const V4: Family = AF_INET as Family;
#[cfg(unix)]
const V6: Family = AF_INET6 as Family;
#[cfg(windows)]
const V4: Family = AF_INET.0;
#[cfg(windows)]
const V6: Family = AF_INET6.0;

const FAMILY: usize = offset_of!(Addr, sa_family);
const HEADER: usize = FAMILY + size_of::<Family>();

/// # Safety
/// A non-null pointer must be live for the supplied length, with family and IP fields initialized
/// when present. Only getifaddrs platforms without a length may rely on the native ABI (`None`):
/// a readable family followed by a complete address of that family.
unsafe fn decode(ptr: *const u8, len: Option<usize>) -> Option<IpAddr> {
    if ptr.is_null() || len.is_some_and(|n| n < HEADER) {
        return None;
    }
    // SAFETY: check the family field first, then the entire family-specific record. Read only
    // initialized fields, never padding. IP octets are already in network order.
    unsafe {
        match ptr.add(FAMILY).cast::<Family>().read_unaligned() {
            V4 if len.is_none_or(|n| n >= size_of::<V4Addr>()) => {
                let ip = ptr.add(offset_of!(V4Addr, sin_addr)).cast::<[u8; 4]>();
                Some(IpAddr::from(ip.read_unaligned()))
            }
            V6 if len.is_none_or(|n| n >= size_of::<V6Addr>()) => {
                let ip = ptr.add(offset_of!(V6Addr, sin6_addr)).cast::<[u8; 16]>();
                Some(IpAddr::from(ip.read_unaligned()))
            }
            _ => None,
        }
    }
}

#[cfg(unix)]
pub(crate) fn addresses(families: Families) -> Vec<InterfaceAddress> {
    use std::ffi::CStr;
    let mut list = std::ptr::null_mut();
    // SAFETY: getifaddrs owns the list, names and addresses until freeifaddrs. On Darwin the
    // first byte of each non-null address is sa_len. Linux supplies no independent byte count.
    unsafe {
        if libc::getifaddrs(&mut list) != 0 || list.is_null() {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut entry = list;
        while let Some(e) = entry.as_ref() {
            entry = e.ifa_next;
            let ptr = e.ifa_addr.cast::<u8>();
            if ptr.is_null() {
                continue;
            }
            #[cfg(target_vendor = "apple")]
            let len = Some(usize::from(ptr.read()));
            #[cfg(not(target_vendor = "apple"))]
            let len = None;
            let Some(ip) = decode(ptr, len) else { continue };
            if matches!(families, Families::Ipv4) && !ip.is_ipv4() {
                continue;
            }
            let flags = e.ifa_flags as libc::c_int;
            out.push(InterfaceAddress {
                name: if matches!(families, Families::All) && !e.ifa_name.is_null() {
                    CStr::from_ptr(e.ifa_name).to_string_lossy().into_owned()
                } else {
                    String::new()
                },
                up: flags & libc::IFF_UP != 0,
                loopback: flags & libc::IFF_LOOPBACK != 0,
                ip,
            });
        }
        libc::freeifaddrs(list);
        out
    }
}

#[cfg(windows)]
// SAFETY: `buffer` describes the live GetAdaptersAddresses allocation containing the socket data.
unsafe fn windows_ip(buffer: std::ops::Range<usize>, ptr: *const u8, length: i32) -> Option<IpAddr> {
    let len = usize::try_from(length).ok()?;
    if len == 0 || ptr.is_null() || !buffer.contains(&ptr.addr()) || len > buffer.end - ptr.addr() {
        return None;
    }
    // SAFETY: the socket address and its declared length fit within the live buffer.
    unsafe { decode(ptr, Some(len)) }
}

#[cfg(windows)]
pub(crate) fn addresses(families: Families) -> Vec<InterfaceAddress> {
    use windows::Win32::NetworkManagement::IpHelper::{
        GetAdaptersAddresses, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST,
        IF_TYPE_SOFTWARE_LOOPBACK, IP_ADAPTER_ADDRESSES_LH,
    };
    use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows::Win32::Networking::WinSock::AF_UNSPEC;

    let family = match families {
        Families::All => AF_UNSPEC,
        Families::Ipv4 => AF_INET,
    };
    let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    let mut size = 32 * 1024u32;
    for _ in 0..3 {
        let capacity = size as usize;
        if capacity < size_of::<IP_ADAPTER_ADDRESSES_LH>() {
            break;
        }
        let mut buffer = vec![0u64; capacity.div_ceil(8)];
        let first = buffer.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        // SAFETY: the allocation has at least size bytes and u64 alignment. On success the OS
        // provides a linked list of adapters, names and unicast records valid until buffer drops.
        let status = unsafe { GetAdaptersAddresses(u32::from(family.0), flags, None, Some(first), &mut size) };
        if status == 111 {
            continue; // ERROR_BUFFER_OVERFLOW: retry with the new size.
        }
        if status != 0 || (size as usize) < size_of::<IP_ADAPTER_ADDRESSES_LH>() || size as usize > capacity {
            break;
        }
        let mut out = Vec::new();
        let mut adapter = first.cast_const();
        // SAFETY: traverse only the successful OS list while buffer is live. Socket addresses
        // are checked separately; unlike list nodes they need not be aligned.
        unsafe {
            let range = first.addr()..first.addr() + size as usize;
            while let Some(a) = adapter.as_ref() {
                adapter = a.Next;
                let name = if matches!(families, Families::All) && !a.AdapterName.is_null() {
                    a.AdapterName.to_string().unwrap_or_default()
                } else {
                    String::new()
                };
                let mut unicast = a.FirstUnicastAddress.cast_const();
                while let Some(u) = unicast.as_ref() {
                    unicast = u.Next;
                    let Some(ip) = windows_ip(range.clone(), u.Address.lpSockaddr.cast(), u.Address.iSockaddrLength)
                    else {
                        continue;
                    };
                    out.push(InterfaceAddress {
                        name: name.clone(),
                        up: a.OperStatus == IfOperStatusUp,
                        loopback: a.IfType == IF_TYPE_SOFTWARE_LOOPBACK,
                        ip,
                    });
                }
            }
        }
        return out;
    }
    Vec::new()
}

#[cfg(all(test, any(unix, windows)))]
mod tests {
    use super::*;

    #[test]
    fn only_complete_ip_addresses_are_read_even_at_an_odd_offset() {
        #[repr(align(8))]
        struct Storage([u8; 65]);
        let mut storage = Storage([0; 65]);
        let bytes = &mut storage.0[1..];
        // SAFETY: null is accepted; all other probes use initialized bytes of the stated length.
        unsafe {
            assert_eq!(decode(std::ptr::null(), Some(bytes.len())), None);
            assert_eq!(decode(bytes.as_ptr(), Some(bytes.len())), None); // AF_UNSPEC
        }
        let v4 = [192, 0, 2, 13];
        let v6 = std::net::Ipv6Addr::LOCALHOST.octets();
        for (family, size, offset, octets, expected) in [
            (
                V4,
                size_of::<V4Addr>(),
                offset_of!(V4Addr, sin_addr),
                &v4[..],
                IpAddr::from(v4),
            ),
            (
                V6,
                size_of::<V6Addr>(),
                offset_of!(V6Addr, sin6_addr),
                &v6[..],
                IpAddr::from(v6),
            ),
        ] {
            bytes[FAMILY..HEADER].copy_from_slice(&family.to_ne_bytes());
            bytes[offset..offset + octets.len()].copy_from_slice(octets);
            // SAFETY: all tested spans fit in storage; the decoder must respect the supplied end.
            unsafe {
                for len in 0..size {
                    assert_eq!(decode(bytes.as_ptr(), Some(len)), None, "len={len}");
                }
                assert_eq!(decode(bytes.as_ptr(), Some(size)), Some(expected));
            }
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_rejects_bad_lengths_and_spans_outside_the_adapter_buffer() {
        let mut bytes = [0u8; size_of::<V4Addr>()];
        bytes[FAMILY..HEADER].copy_from_slice(&V4.to_ne_bytes());
        let ptr = bytes.as_ptr();
        let range = ptr.addr()..ptr.addr() + bytes.len();
        // SAFETY: the live bytes cover the entire range. Invalid spans must fail before reading.
        unsafe {
            for length in [-1, 0, 1, bytes.len() as i32 - 1, bytes.len() as i32 + 1] {
                assert_eq!(windows_ip(range.clone(), ptr, length), None);
            }
            assert_eq!(windows_ip(range.clone(), std::ptr::null(), 16), None);
            assert_eq!(windows_ip(range.clone(), ptr.add(1), bytes.len() as i32), None);
            assert_eq!(windows_ip(range, ptr, bytes.len() as i32), Some(IpAddr::from([0; 4])));
        }
    }
}
