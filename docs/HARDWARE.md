# Computers VetraOS was tried on

Only what somebody really tested is listed. "Yes" means it worked without a manual step. "Not recorded" means nobody wrote down a result.

| Computer | Version | Starts | Graphics | Wi-Fi | Sound and microphone | Brightness keys | Sleep | Local AI uses the graphics card | Notes |
|---|---|---|---|---|---|---|---|---|---|
| ASUS TUF Gaming A15 FA506IHRB (Ryzen 5 4600H, GeForce GTX 1650, MediaTek MT7921) | 2.7 | Yes | Yes, NVIDIA driver 550 | not recorded | not recorded | not recorded | not recorded | Yes, through Vulkan | The computer VetraOS is developed on |
| Virtual machine (QEMU 11.2, UEFI) | 1.0 image, installer of 2.7.1 | Yes | Without acceleration | no network in the test | not tested | not tested | not tested | not tested | Installed next to a pretend Windows with `tests/vm` |

## Add yours

Open an issue with the form [Hardware report](https://github.com/Astra321/vetraos/issues/new?template=hardware.yml). The live USB stick is enough, nothing has to be installed. A computer on which something does not work is just as useful as one where everything does.

The form asks for the file `/var/log/vetra-hw-detect.log`. It holds the model of the computer, the graphics and network chips, and the driver packages. It holds no names, passwords or serial numbers. Read it before you paste it: issues are public.
