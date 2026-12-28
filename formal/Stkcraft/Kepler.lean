import Stkcraft.Scientific

namespace Stkcraft

/- The rational centers are witnesses only. Every enclosure is checked in ℝ.
   No trigonometric value computed by the host is a hypothesis. -/
private def SinBox (x y r : ℝ) : Prop :=
  y - r ≤ Real.sin x ∧ Real.sin x ≤ y + r

private theorem small_box {x y r : ℝ} (h : |x| ≤ 1)
    (hl : y-r ≤ x - x^3/6 - |x|^4*(5/96))
    (hu : x - x^3/6 + |x|^4*(5/96) ≤ y+r) : SinBox x y r := by
  obtain ⟨a,b⟩ := abs_le.mp (Real.sin_bound h)
  constructor
  · linarith only [hl,a]
  · linarith only [hu,b]

private theorem triple_box {x y r z w t : ℝ} (box : SinBox x y r)
    (he : z = 3*x) (hp : 0 ≤ y-r)
    (hl : w-t ≤ 3*(y-r) - 4*(y+r)^3)
    (hu : 3*(y+r) - 4*(y-r)^3 ≤ w+t) : SinBox z w t := by
  obtain ⟨a,b⟩ := box
  have c := pow_le_pow_left hp a 3
  have d := pow_le_pow_left (hp.trans a) b 3
  unfold SinBox
  rw [he, Real.sin_three_mul]
  constructor
  · linarith only [hl,a,d]
  · linarith only [hu,b,c]

private theorem from_box {e M x y r ε : ℝ} (box : SinBox x y r)
    (he : 0 ≤ e) (he' : e < 1)
    (hl : -(ε*(1-e)) ≤ x - e*(y+r) - M)
    (hu : x - e*(y-r) - M ≤ ε*(1-e)) :
    ∃ E : ℝ, keplerMean e E = M ∧ |x-E| ≤ ε := by
  obtain ⟨_,E,_,hE,_,_,bound,_⟩ := kepler_solution e M he he'
  refine ⟨E,hE,(bound x).trans ((div_le_iff (by linarith : 0 < 1-e)).mpr ?_)⟩
  obtain ⟨a,b⟩ := box
  unfold keplerMean
  apply abs_le.mpr
  constructor
  · linarith only [hl,mul_le_mul_of_nonneg_left b he]
  · linarith only [hu,mul_le_mul_of_nonneg_left a he]

-- Vallado et al. case 00005. Exact binary64 inputs in radians and returned root.
set_option maxHeartbeats 1600000 in
theorem kepler_00005 :
    ∃ E : ℝ, keplerMean (6700156486586567/36028797018963968) E = 6076424377368997/18014398509481984 ∧
      |7417118701507134/18014398509481984 - E| ≤ 1/1000000000000000 := by
  let x : ℝ := 7417118701507134/18014398509481984
  have b11 : SinBox (x/177147) (5487965262991006/2361183241434822606848) (2/177147/10^16) := by
    have ha : |x/177147| = x/177147 := abs_of_nonneg (by norm_num [x])
    apply small_box <;> rw [ha] <;> norm_num [x]
  have b10 : SinBox (x/59049) (8231947894427216/1180591620717411303424) (4/59049/10^16) := by
    apply triple_box b11 <;> norm_num [x]
  have b9 : SinBox (x/19683) (6173960920420183/295147905179352825856) (6/19683/10^16) := by
    apply triple_box b10 <;> norm_num [x]
  have b8 : SinBox (x/6561) (4630470687613592/73786976294838206464) (8/6561/10^16) := by
    apply triple_box b9 <;> norm_num [x]
  have b7 : SinBox (x/2187) (6945705994949530/36893488147419103232) (10/2187/10^16) := by
    apply triple_box b8 <;> norm_num [x]
  have b6 : SinBox (x/729) (5209279250033856/9223372036854775808) (12/729/10^16) := by
    apply triple_box b7 <;> norm_num [x]
  have b5 : SinBox (x/243) (7813915551644331/4611686018427387904) (14/243/10^16) := by
    apply triple_box b6 <;> norm_num [x]
  have b4 : SinBox (x/81) (5860414230768309/1152921504606846976) (16/81/10^16) := by
    apply triple_box b5 <;> norm_num [x]
  have b3 : SinBox (x/27) (8790318504603517/576460752303423488) (18/27/10^16) := by
    apply triple_box b4 <;> norm_num [x]
  have b2 : SinBox (x/9) (6590694909259261/144115188075855872) (20/9/10^16) := by
    apply triple_box b3 <;> norm_num [x]
  have b1 : SinBox (x/3) (4929237218309783/36028797018963968) (22/3/10^16) := by
    apply triple_box b2 <;> norm_num [x]
  have b : SinBox x (7209324702423265/18014398509481984) (28/10^16) := by
    apply triple_box b1 <;> norm_num [x]
  apply from_box b <;> norm_num [x]

end Stkcraft
