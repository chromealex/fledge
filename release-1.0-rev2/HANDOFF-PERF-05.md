# PERF-05

Fix PNG filter selection loop: after evaluating five candidates the loop counter is 5, not 4. Skip redundant encoding when candidate 4 wins and always write the winning filter tag. Other candidates and forced filters unchanged; scoring, compression and benchmark workloads unchanged. Tests and measurements deferred.
