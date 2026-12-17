# Teemo lists against the Hard AI (Windows). From the project folder:
#   powershell -ExecutionPolicy Bypass -File tools\hard_test.ps1
#   powershell -ExecutionPolicy Bypass -File tools\hard_test.ps1 -Games 100 -Me normal
# -Games: games against each of the 20 meta decks (50 = 1,000 games per list)
# -Me / -Opp: hard or normal, for your lists / the meta decks
# Results are also saved to hard_results.txt.
param([int]$Games = 50, [string]$Me = "hard", [string]$Opp = "hard")
$lists = @("decks/teemo_best.txt", "decks/teemo_best_v1.txt", "decks/teemo_caleb_tuned.txt", "decks/teemo_caleb.txt")
cargo run --release --example compare -- --games $Games --me $Me --opp $Opp $lists | Tee-Object -FilePath hard_results.txt
