#   <img src="design_resources/sapling_logo.svg" alt="icon" style="height: 1em; vertical-align: -0.02em;">  About Sapling


Installing linux, even Linux From Scratch, relies heavily on pre-compiled binaries. We thought we could do better, and we have. This is **Sapling**: a Linux distribution with one binary dependency.
___
## Design Goals
The Sapling Project follows these five design goals.

1. **Everything from source.**
    - All programs build from auditable sources, bootstrapped from a small seed that's possible to read and understand. 
2. **Reproducibility over interactivity.**
    - It should be trivial to configure and rebuild one's system with a few simple commands. A large shell script or list of manually executed steps is not sufficient for a system to be 'reproducible'. Where possible, the final system should not be a product of the order in which it was constructed.
3. **the user is smart, don't hide things from them.**
    - No section of the installation process should be swept under the rug for the sake of simplicity.
4. **Getting new software should not be hard.**
    - If one has a package definition, it should take one command to install it. If one has the correct source files, network should not be required.
5. **Everything configurable is plain text, and easy to edit.**
    - A basic text editor like vi or nano should be sufficient to configure all programs and create declarative package management.

___

## Target Audience

| Look elsewhere if you:       | Use Sapling if you:                              |
| ---------------------------- | ------------------------------------------------ |
| are brand new to Linux       | want hands-on control at every level             |
| want fast system updates     | care deeply about where your software comes from |
| want an OS that 'just works' | think of your OS as a hobby                      |

___
## Inspiration

Sapling is inspired by several distributions. On the package management side, Arch Linux and Gentoo were the main inspirations. We were captured by the idea of declarative package management, but the modify -> rebuild -> switch loop as seen in NixOS never really felt right. 

Sapling's Graft package manager provides the best of both declarative and imperative package management. Declarative management is trivial with the `system` package, while individual packages can still be added and removed from the command line.

Sapling's installation process is most heavily taken from Linux From Scratch. The agency and freedom provided by LFS are matched by no other mainstream distribution, but there were still improvements to be made. 

For one, you need a functional linux system to install from. This means relying on precompiled binaries somewhere in the toolchain, and potential for a 'trusting trust' attack. Also, installing Linux From Scratch means hours of tediously copy-and-pasting commands, and one mistake or cut corner means the system isn't guarenteed to be the same every time. Sapling fixes both of those issues with bootstrapping from the EFI environment and a more automated installation process.
___
## Project Status and Timeline

Nothing is functional yet.
