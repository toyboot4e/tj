// The sums of the numbers from 1 to each `n`.
// verification-helper: LOCALCASE ./cases
// verification-helper: TLE 0.5
#include <iostream>

int main() {
    int q;
    std::cin >> q;
    while (q--) {
        long long n;
        std::cin >> n;
        // Otherwise compilers replace the loop with the formula.
        volatile long long sum = 0;
        for (long long i = 1; i <= n; i++) sum = sum + i;
        std::cout << sum << '\n';
    }
}
