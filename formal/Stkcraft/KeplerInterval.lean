import Stkcraft.Scientific

/- Fixed-point certificates proposed by Rust. Only integer inequalities and
   previously proved real identities are needed to check a witness. -/
namespace Stkcraft.KeplerInterval

def Box (d x l u : ℤ) : Prop :=
  (l : ℝ)/d ≤ Real.sin ((x : ℝ)/d) ∧ Real.sin ((x : ℝ)/d) ≤ (u : ℝ)/d

theorem start {d x l u : ℤ} (hd : 0 < d) (hx : 0 ≤ x ∧ x ≤ d)
    (hl : 96*l*d^3 ≤ 96*x*d^3 - 16*x^3*d - 5*x^4)
    (hu : 96*x*d^3 - 16*x^3*d + 5*x^4 ≤ 96*u*d^3) :
    Box d x l u := by
  have h : (0 : ℝ) < d := by exact_mod_cast hd
  have a : (0 : ℝ) ≤ x := by exact_mod_cast hx.1
  have b : (x : ℝ) ≤ d := by exact_mod_cast hx.2
  have absx := abs_of_nonneg (div_nonneg a h.le)
  have t := Real.sin_bound (x := (x : ℝ)/d) (by rw [absx]; exact (div_le_one h).mpr b)
  rw [absx] at t
  have lo : (96:ℝ)*l*(d:ℝ)^3 ≤ 96*x*(d:ℝ)^3 - 16*(x:ℝ)^3*d - 5*(x:ℝ)^4 := by exact_mod_cast hl
  have hi : (96:ℝ)*x*(d:ℝ)^3 - 16*(x:ℝ)^3*d + 5*(x:ℝ)^4 ≤ 96*u*(d:ℝ)^3 := by exact_mod_cast hu
  obtain ⟨tl,tu⟩ := abs_le.mp t
  constructor
  · have aux : (x:ℝ)/d - ((x:ℝ)/d)^3/6 - ((x:ℝ)/d)^4*(5/96) ≤ Real.sin ((x:ℝ)/d) := by
      linarith only [tl]
    apply le_trans _ aux
    field_simp
    apply (div_le_div_iff (by positivity) (by positivity)).mpr
    linarith only [mul_le_mul_of_nonneg_right lo (show 0 ≤ (d:ℝ)^5 by positivity)]
  · have aux : Real.sin ((x:ℝ)/d) ≤ (x:ℝ)/d - ((x:ℝ)/d)^3/6 + ((x:ℝ)/d)^4*(5/96) := by
      linarith only [tu]
    apply aux.trans
    field_simp
    apply (div_le_div_iff (by positivity) (by positivity)).mpr
    linarith only [mul_le_mul_of_nonneg_right hi (show 0 ≤ (d:ℝ)^5 by positivity)]

-- Checking the next numerator explicitly avoids asking the elaborator to
-- identify a large integer literal with a product by definitional reduction.
theorem triple {d x l u a b z : ℤ} (box : Box d x l u) (hd : 0 < d) (hp : 0 ≤ l)
    (hl : a*d^2 ≤ 3*l*d^2 - 4*u^3)
    (hu : 3*u*d^2 - 4*l^3 ≤ b*d^2) (hz : z = 3*x) : Box d z a b := by
  rw [hz]
  have h : (0 : ℝ) < d := by exact_mod_cast hd
  have h0 : (0 : ℝ) ≤ l := by exact_mod_cast hp
  have lo : (a:ℝ)*d^2 ≤ 3*l*(d:ℝ)^2 - 4*(u:ℝ)^3 := by exact_mod_cast hl
  have hi : 3*u*(d:ℝ)^2 - 4*(l:ℝ)^3 ≤ b*(d:ℝ)^2 := by exact_mod_cast hu
  obtain ⟨p,q⟩ := box
  have lp := div_nonneg h0 h.le
  have r := pow_le_pow_left lp p 3
  have s := pow_le_pow_left (lp.trans p) q 3
  unfold Box
  rw [Int.cast_mul, show ((3:ℤ):ℝ) = 3 by norm_num, mul_div_assoc, Real.sin_three_mul]
  constructor
  · have aux : (a:ℝ)/d ≤ 3*((l:ℝ)/d) - 4*((u:ℝ)/d)^3 := by
      field_simp
      apply (div_le_div_iff (by positivity) (by positivity)).mpr
      linarith only [mul_le_mul_of_nonneg_right lo (show 0 ≤ (d:ℝ)^2 by positivity)]
    linarith only [p,s,aux]
  · have aux : 3*((u:ℝ)/d) - 4*((l:ℝ)/d)^3 ≤ (b:ℝ)/d := by
      field_simp
      apply (div_le_div_iff (by positivity) (by positivity)).mpr
      linarith only [mul_le_mul_of_nonneg_right hi (show 0 ≤ (d:ℝ)^2 by positivity)]
    linarith only [q,r,aux]

theorem finish {d x l u e m b : ℤ} (box : Box d x l u) (hd : 0 < d) (hb : 0 < b)
    (he : 0 ≤ e ∧ e < d)
    (hl : -(d*(d-e)) ≤ ((x-m)*d - e*u)*b)
    (hu : ((x-m)*d - e*l)*b ≤ d*(d-e)) :
    ∃ E : ℝ, keplerMean ((e:ℝ)/d) E = (m:ℝ)/d ∧ |(x:ℝ)/d-E| ≤ 1/(b:ℝ) := by
  have h : (0 : ℝ) < d := by exact_mod_cast hd
  have ep := div_nonneg (show (0:ℝ) ≤ e by exact_mod_cast he.1) h.le
  have el := (div_lt_one h).mpr (show (e:ℝ) < d by exact_mod_cast he.2)
  have lo : -((d:ℝ)*(d-e)) ≤ ((x-m:ℝ)*d - e*u)*b := by exact_mod_cast hl
  have hi : ((x-m:ℝ)*d - e*l)*b ≤ (d:ℝ)*(d-e) := by exact_mod_cast hu
  obtain ⟨_,E,_,hE,_,_,bound,_⟩ := kepler_solution _ ((m:ℝ)/d) ep el
  refine ⟨E,hE,(bound ((x:ℝ)/d)).trans ((div_le_iff (by linarith : 0 < 1-(e:ℝ)/d)).mpr ?_)⟩
  obtain ⟨p,q⟩ := box
  unfold keplerMean
  apply abs_le.mpr
  constructor
  · have aux : -(1/(b:ℝ)*(1-(e:ℝ)/d)) ≤ (x:ℝ)/d - (e:ℝ)/d*((u:ℝ)/d) - (m:ℝ)/d := by
      field_simp
      apply (div_le_div_iff (by positivity) (by positivity)).mpr
      linarith only [mul_le_mul_of_nonneg_right lo (show 0 ≤ (d:ℝ)^3 by positivity)]
    linarith only [aux,mul_le_mul_of_nonneg_left q ep]
  · have aux : (x:ℝ)/d - (e:ℝ)/d*((l:ℝ)/d) - (m:ℝ)/d ≤ 1/(b:ℝ)*(1-(e:ℝ)/d) := by
      field_simp
      apply (div_le_div_iff (by positivity) (by positivity)).mpr
      linarith only [mul_le_mul_of_nonneg_right hi (show 0 ≤ (d:ℝ)^3 by positivity)]
    linarith only [aux,mul_le_mul_of_nonneg_left p ep]

theorem reflect {e m x ε : ℝ} (h : ∃ E : ℝ, keplerMean e E = m ∧ |x-E| ≤ ε) :
    ∃ E : ℝ, keplerMean e E = -m ∧ |-x-E| ≤ ε := by
  obtain ⟨E,he,hx⟩ := h
  refine ⟨-E,?_,?_⟩
  · rw [← he]
    unfold keplerMean
    rw [Real.sin_neg]
    ring
  · rwa [show -x - -E = -(x-E) by ring, abs_neg]

end Stkcraft.KeplerInterval
