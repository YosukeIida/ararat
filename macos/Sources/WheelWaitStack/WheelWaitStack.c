#include "WheelWaitStack.h"
#include <mach/mach.h>
#include <mach/mach_time.h>
#include <mach/mach_vm.h>
#include <pthread.h>
#include <stdatomic.h>

static _Atomic(pthread_t) main_thread;

void wheel_register_main(void) {
    if (pthread_main_np()) atomic_store(&main_thread, pthread_self());
}

#if defined(__arm64__)
static void walk(thread_t thread, uintptr_t low, uintptr_t high, uint64_t deadline,
                 WheelWaitStack *stack) {
    arm_thread_state64_t state;
    mach_msg_type_number_t count = ARM_THREAD_STATE64_COUNT;
    stack->result = thread_get_state(thread, ARM_THREAD_STATE64, (thread_state_t)&state, &count);
    if (stack->result != KERN_SUCCESS || count != ARM_THREAD_STATE64_COUNT) {
        stack->status = "registers";
        return;
    }
    uintptr_t sp = arm_thread_state64_get_sp(state);
    uintptr_t fp = arm_thread_state64_get_fp(state);
    stack->addresses[stack->count++] = arm_thread_state64_get_pc(state);
    uintptr_t lr = arm_thread_state64_get_lr(state) & 0x0000ffffffffffffULL;
    if (lr) stack->addresses[stack->count++] = lr;
    while (fp) {
        if (stack->count == sizeof(stack->addresses) / sizeof(stack->addresses[0])) {
            stack->status = "depth";
            return;
        }
        if (mach_absolute_time() >= deadline) {
            stack->status = "budget";
            return;
        }
        struct { uintptr_t next, caller; } frame;
        if (sp < low || fp < sp || (fp & 15) || fp > high - sizeof(frame)) {
            stack->status = "bounds";
            return;
        }
        mach_vm_size_t bytes = 0;
        stack->result = mach_vm_read_overwrite(mach_task_self(), fp, sizeof(frame),
                                               (mach_vm_address_t)&frame, &bytes);
        if (stack->result != KERN_SUCCESS || bytes != sizeof(frame)) {
            stack->status = "read";
            return;
        }
        uintptr_t caller = frame.caller & 0x0000ffffffffffffULL;
        if (caller && caller != stack->addresses[stack->count - 1])
            stack->addresses[stack->count++] = caller;
        sp = fp + sizeof(frame);
        fp = frame.next;
    }
    stack->status = "end";
}
#endif

WheelWaitStack wheel_capture_wait(void) {
    WheelWaitStack stack = {.status = "unsupported"};
#if defined(__arm64__)
    pthread_t main = atomic_load(&main_thread);
    if (!main || pthread_main_np()) {
        stack.status = "target";
        return stack;
    }
    thread_t thread = pthread_mach_thread_np(main);
    uintptr_t high = (uintptr_t)pthread_get_stackaddr_np(main);
    size_t size = pthread_get_stacksize_np(main);
    mach_timebase_info_data_t scale;
    if (!MACH_PORT_VALID(thread) || size < 16 || size > high ||
        mach_timebase_info(&scale) != KERN_SUCCESS || !scale.numer || !scale.denom) {
        stack.status = "setup";
        return stack;
    }
    thread_basic_info_data_t info;
    mach_msg_type_number_t count = THREAD_BASIC_INFO_COUNT;
    stack.result = thread_info(thread, THREAD_BASIC_INFO, (thread_info_t)&info, &count);
    if (stack.result != KERN_SUCCESS || count != THREAD_BASIC_INFO_COUNT) {
        stack.status = "state";
        return stack;
    }
    if (info.run_state != TH_STATE_WAITING || info.suspend_count) {
        stack.status = "not_waiting";
        return stack;
    }
    uint64_t start = mach_absolute_time();
    stack.result = thread_suspend(thread);
    if (stack.result != KERN_SUCCESS) {
        stack.status = "suspend";
        return stack;
    }
    walk(thread, high - size, high, start + 250000ULL * scale.denom / scale.numer, &stack);
    kern_return_t resume = thread_resume(thread);
    if (resume != KERN_SUCCESS) {
        if (thread_resume(thread) != KERN_SUCCESS) __builtin_trap();
        stack.status = "resume_retry";
        stack.result = resume;
    }
    stack.suspended_ns = (mach_absolute_time() - start) * scale.numer / scale.denom;
#endif
    return stack;
}
