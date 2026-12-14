#pragma once

#include <stdint.h>

typedef struct {
    uintptr_t addresses[24];
    uint32_t count;
    int32_t result;
    uint64_t suspended_ns;
    const char *status;
} WheelWaitStack;

void wheel_register_main(void);
WheelWaitStack wheel_capture_wait(void);
