#!/bin/bash
set -e
cp "$1" "${1}.elf"
/opt/st/STM32CubeProgrammer-2.17.0/bin/STM32_Programmer_CLI \
    -c port=SWD \
    -w "${1}.elf" \
    -rst
