#ifndef RUNNER_SINGLE_INSTANCE_H_
#define RUNNER_SINGLE_INSTANCE_H_

#include <windows.h>

// Returns false if Toss already runs in this session. That instance is then
// asked to show its window, and this one must exit.
bool ClaimSingleInstance();

// The message that asks a running instance to show its window.
UINT ShowInstanceMessage();

#endif  // RUNNER_SINGLE_INSTANCE_H_
