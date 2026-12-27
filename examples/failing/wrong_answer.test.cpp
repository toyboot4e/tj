// The sums of the numbers from 1 to each `n`.
// verification-helper: LOCALCASE ./cases
#include <iostream>

int main() {
    int q;
    std::cin >> q;
    while (q--) {
        unsigned n;
        std::cin >> n;
        // This overflows if `n` is large.
        std::cout << n * (n + 1) / 2 << '\n';
    }
}
