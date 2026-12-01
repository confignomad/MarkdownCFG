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

- [x] Checklists: type an x in the brackets to tick an item
- [ ] Use the **[ ] List** button to make one

> [!WARNING]
> Note and warning boxes come from the **Quote** button, e.g. for
> "this reloads the switch".

## Cisco blocks

Tag a code block with `cisco` (covers IOS, IOS-XE, NX-OS and ASA):

```cisco
hostname CORE-SW1
!
ip routing
ipv6 unicast-routing
!
vlan 100
 name USERS
!
interface GigabitEthernet1/0/1
 description Uplink to R1
 no switchport
 ip address 10.1.1.2 255.255.255.0
 ipv6 address 2001:db8:10::2/64
 no shutdown
!
interface Vlan100
 description Users
 ip address 192.168.100.1 255.255.255.0
 no shutdown
!
access-list 10 permit 192.168.0.0 0.0.255.255
access-list 10 deny any log
!
line vty 0 4
 access-class 10 in
 transport input ssh
! SSH also needs: ip domain name, crypto key generate rsa, and a login method
```

## Show output blocks

Tag pasted command output with `show` (or `output`): status words stand out:

```show
CORE-SW1#show ip interface brief
Interface              IP-Address      OK? Method Status                Protocol
GigabitEthernet1/0/1   10.1.1.2        YES manual up                    up
GigabitEthernet1/0/2   unassigned      YES unset  administratively down down
Vlan100                192.168.100.1   YES NVRAM  up                    up
```

## Bash blocks

Tag a code block with `bash` (or `sh` / `shell`) for Linux scripts:

```bash
#!/bin/bash
# Bring up each uplink and check the gateway through it
for IFACE in eth0 eth1; do
    sudo ip link set "$IFACE" up
    sleep 3   # give the link time to negotiate before testing
    if ping -c 2 -W 1 -I "$IFACE" 192.168.1.1 > /dev/null 2>&1; then
        echo "Gateway reachable on $IFACE"
    else
        echo "Gateway NOT reachable on $IFACE"
    fi
done
```

## Junos blocks

Tag a code block with `junos` (set style or brace style):

```junos
# set style
set system host-name EDGE-R2
set interfaces ge-0/0/0 unit 0 family inet address 172.16.0.1/30
# SSH to the router only from the management network
set firewall family inet filter PROTECT-RE term allow-ssh from source-address 192.168.100.0/24
set firewall family inet filter PROTECT-RE term allow-ssh from protocol tcp
set firewall family inet filter PROTECT-RE term allow-ssh from destination-port ssh
set firewall family inet filter PROTECT-RE term allow-ssh then accept
set firewall family inet filter PROTECT-RE term block-ssh from protocol tcp
set firewall family inet filter PROTECT-RE term block-ssh from destination-port ssh
set firewall family inet filter PROTECT-RE term block-ssh then discard
# Everything else (routing protocols, ICMP, NTP...) is still allowed
set firewall family inet filter PROTECT-RE term accept-rest then accept
set interfaces lo0 unit 0 family inet filter input PROTECT-RE
```

## Colors

Choose **View > Edit colors** to change the highlight colors, then save
(**Ctrl+S**): the new colors apply right away.

> Example addresses use private (RFC 1918) and documentation
> (2001:db8::/32) ranges.
