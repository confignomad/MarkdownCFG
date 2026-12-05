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

## Code blocks

Pick a language from the **```** button, or type the tag after the opening
fence yourself. Every block below is a different tag, A to Z.

### Bash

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

### Cisco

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

### Jinja

Tag a template with `jinja` (or `j2`): Cisco colors, with the
`{{ variables }}`, `{% logic %}` and `{# comments #}` standing out:

```jinja
{# Access switch: one block per user VLAN #}
hostname {{ hostname }}
!
{% for vlan in vlans %}
vlan {{ vlan.id }}
 name {{ vlan.name | upper }}
!
{% endfor %}
interface Vlan{{ mgmt_vlan }}
 ip address {{ mgmt_ip }} {{ mgmt_mask }}
 no shutdown
!
{% if snmp_location %}
snmp-server location {{ snmp_location }}
{% endif %}
```

### JSON

Tag a code block with `json`:

```json
{
  "hostname": "CORE-SW1",
  "mgmt_ip": "192.168.100.1",
  "vlans": [
    { "id": 100, "name": "USERS" },
    { "id": 200, "name": "VOICE" }
  ],
  "ssh_only": true
}
```

### Junos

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

### Python

Tag a code block with `python` (or `py`):

```python
import ipaddress


def usable_hosts(cidr):
    """Every address a host can use in this subnet."""
    net = ipaddress.ip_network(cidr, strict=False)
    return list(net.hosts())


# Print the first and last usable address of each user subnet
for subnet in ["192.168.100.0/24", "10.1.1.0/30"]:
    hosts = usable_hosts(subnet)
    print(f"{subnet}: {hosts[0]} - {hosts[-1]} ({len(hosts)} hosts)")
```

### Show output

Tag pasted command output with `show` (or `output`): status words stand out:

```show
CORE-SW1#show ip interface brief
Interface              IP-Address      OK? Method Status                Protocol
GigabitEthernet1/0/1   10.1.1.2        YES manual up                    up
GigabitEthernet1/0/2   unassigned      YES unset  administratively down down
Vlan100                192.168.100.1   YES NVRAM  up                    up
```

### YAML

Tag a code block with `yaml` (or `yml`), e.g. the data for the Jinja
template above:

```yaml
# Site data for the access switch template
hostname: CORE-SW1
mgmt_vlan: 100
mgmt_ip: 192.168.100.1
mgmt_mask: 255.255.255.0
vlans:
  - id: 100
    name: users
  - id: 200
    name: voice
```

### Plain

A fence with no tag is a plain terminal block, with no colors:

```
Anything goes here, shown exactly as typed.
```

## Colors

Choose **View > Edit colors** to change the highlight colors, then save
(**Ctrl+S**): the new colors apply right away.

> Example addresses use private (RFC 1918) and documentation
> (2001:db8::/32) ranges.
