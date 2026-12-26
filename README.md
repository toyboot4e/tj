# Metrics

CI writes this branch. All the records are in `history.jsonl`.

## Executable size (MB)

```mermaid
xychart-beta
    title "Darwin arm64"
    x-axis ["339cfd3", "3e1d2b2", "e55fc2a", "fdfedc7", "f5110e0", "ce85a6c", "4b5cffa", "8877f75"]
    line [6.931, 6.948, 6.948, 6.998, 7.13, 7.246, 5.025, 5.025]
```

```mermaid
xychart-beta
    title "Linux x86_64"
    x-axis ["339cfd3", "3e1d2b2", "e55fc2a", "fdfedc7", "f5110e0", "ce85a6c", "4b5cffa", "8877f75"]
    line [9.088, 9.11, 9.11, 9.16, 9.338, 9.463, 6.313, 6.314]
```

```mermaid
xychart-beta
    title "Windows_NT x86_64"
    x-axis ["339cfd3", "3e1d2b2", "e55fc2a", "fdfedc7", "f5110e0", "ce85a6c", "4b5cffa", "8877f75"]
    line [8.005, 8.025, 8.025, 8.079, 8.307, 8.479, 6.66, 6.662]
```

## Dependencies (crates)

```mermaid
xychart-beta
    title "Darwin arm64"
    x-axis ["339cfd3", "3e1d2b2", "e55fc2a", "fdfedc7", "f5110e0", "ce85a6c", "4b5cffa", "8877f75"]
    line [188, 188, 188, 188, 188, 188, 153, 153]
```

```mermaid
xychart-beta
    title "Linux x86_64"
    x-axis ["339cfd3", "3e1d2b2", "e55fc2a", "fdfedc7", "f5110e0", "ce85a6c", "4b5cffa", "8877f75"]
    line [183, 183, 183, 183, 183, 183, 148, 148]
```

```mermaid
xychart-beta
    title "Windows_NT x86_64"
    x-axis ["339cfd3", "3e1d2b2", "e55fc2a", "fdfedc7", "f5110e0", "ce85a6c", "4b5cffa", "8877f75"]
    line [203, 203, 203, 203, 203, 203, 168, 168]
```

## Clean release build (s)

```mermaid
xychart-beta
    title "Darwin arm64"
    x-axis ["3e1d2b2", "e55fc2a", "fdfedc7", "f5110e0", "ce85a6c", "4b5cffa", "8877f75"]
    line [177.035, 132.887, 171.17, 175.267, 120.161, 102.955, 103.845]
```

```mermaid
xychart-beta
    title "Linux x86_64"
    x-axis ["3e1d2b2", "e55fc2a", "fdfedc7", "f5110e0", "ce85a6c", "4b5cffa", "8877f75"]
    line [79.726, 78.767, 75.023, 88.279, 105.276, 74.28, 85.682]
```

```mermaid
xychart-beta
    title "Windows_NT x86_64"
    x-axis ["3e1d2b2", "e55fc2a", "fdfedc7", "f5110e0", "ce85a6c", "4b5cffa", "8877f75"]
    line [228.305, 159.125, 189.526, 137.534, 225.742, 93.476, 140.541]
```

## `tj --version` (relative)

```mermaid
xychart-beta
    title "Darwin arm64"
    x-axis ["339cfd3", "3e1d2b2", "e55fc2a", "fdfedc7", "f5110e0", "ce85a6c", "4b5cffa", "8877f75"]
    line [2.044, 1.902, 1.899, 2.215, 2.047, 2.14, 1.865, 1.767]
```

```mermaid
xychart-beta
    title "Linux x86_64"
    x-axis ["339cfd3", "3e1d2b2", "e55fc2a", "fdfedc7", "f5110e0", "ce85a6c", "4b5cffa", "8877f75"]
    line [1.798, 2.057, 1.962, 2.02, 1.911, 1.944, 1.822, 1.842]
```

```mermaid
xychart-beta
    title "Windows_NT x86_64"
    x-axis ["339cfd3", "3e1d2b2", "e55fc2a", "fdfedc7", "f5110e0", "ce85a6c", "4b5cffa", "8877f75"]
    line [1.196, 1.151, 1.134, 1.151, 1.235, 1.154, 1.881, 1.797]
```

## `tj test` with 50 cases (relative)

```mermaid
xychart-beta
    title "Darwin arm64"
    x-axis ["339cfd3", "3e1d2b2", "e55fc2a", "fdfedc7", "f5110e0", "ce85a6c", "4b5cffa", "8877f75"]
    line [1.056, 1.028, 1.019, 0.975, 1.107, 1.039, 1.134, 1.061]
```

```mermaid
xychart-beta
    title "Linux x86_64"
    x-axis ["339cfd3", "3e1d2b2", "e55fc2a", "fdfedc7", "f5110e0", "ce85a6c", "4b5cffa", "8877f75"]
    line [1.09, 1.049, 1.05, 1.047, 1.035, 0.718, 0.633, 0.689]
```

```mermaid
xychart-beta
    title "Windows_NT x86_64"
    x-axis ["339cfd3", "3e1d2b2", "e55fc2a", "fdfedc7", "f5110e0", "ce85a6c", "4b5cffa", "8877f75"]
    line [1.052, 1.036, 1.041, 1.052, 1.043, 0.652, 0.621, 0.635]
```
