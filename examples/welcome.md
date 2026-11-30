# Welcome to Markdown CFG

Type on the **left**, see the result on the *right*. Drag the divider to resize.

Use the toolbar above the editor to format text, and **Ctrl +** / **Ctrl -**
to zoom.

## The basics

- **Bold** with `**text**`, *italic* with `*text*`
- Headings with `#`, `##`, `###`
- Links: [Rust](https://www.rust-lang.org)
- Images: `![alt text](images/diagram.png)` - relative to your .md file

1. Numbered lists
2. work too

## Cisco blocks

Tag a code block with `cisco` (covers IOS, IOS-XE, NX-OS and ASA):

```cisco
hostname CORE-SW1
!
interface GigabitEthernet0/1
 description Uplink to R1
 ip address 10.1.1.2 255.255.255.0
 ipv6 address 2001:db8:10::2/64
 no shutdown
!
interface Vlan100
 ip address 192.168.100.1 255.255.255.0
!
access-list 10 permit 192.168.0.0 0.0.255.255
access-list 10 deny any
```

## Bash blocks

Tag a code block with `bash` (or `sh` / `shell`) for Linux scripts:

```bash
#!/bin/bash
# Bring up the uplinks and check the gateway
for IFACE in eth0 eth1; do
    sudo ip link set "$IFACE" up
done
if ping -c 2 -W 1 192.168.1.1 > /dev/null; then
    echo "Gateway reachable on $IFACE"
fi
```

## Junos blocks

```junos
# set style
set system host-name EDGE-R2
set interfaces ge-0/0/0 unit 0 family inet address 172.16.0.1/30
set firewall filter PROTECT term ssh then accept
set firewall filter PROTECT term other then discard
```

## Colors

Choose **View > Edit colors** to change the highlight colors, save,
then **View > Reload colors**.

> Example addresses use private (RFC 1918) and documentation
> (2001:db8::/32) ranges.
