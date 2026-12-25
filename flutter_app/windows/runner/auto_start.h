#ifndef RUNNER_AUTO_START_H_
#define RUNNER_AUTO_START_H_

#include <windows.h>

// Starts this executable when the user signs in, or stops doing so.
LSTATUS SetAutoStart(bool enabled);

// Whether Windows starts this very executable. An entry left behind by a copy
// in another folder does not count.
bool IsAutoStartEnabled();

#endif  // RUNNER_AUTO_START_H_
