#pragma once
#include <algorithm>
#include <string>
#include <vector>

/// The length of the longest common prefix of `s` and each suffix of it.
inline std::vector<int> z_algorithm(const std::string &s) {
    int n = s.size();
    std::vector<int> z(n, n);
    for (int i = 1, l = 0, r = 0; i < n; i++) {
        z[i] = i < r ? std::min(r - i, z[i - l]) : 0;
        while (i + z[i] < n && s[z[i]] == s[i + z[i]]) z[i]++;
        if (i + z[i] > r) l = i, r = i + z[i];
    }
    return z;
}
