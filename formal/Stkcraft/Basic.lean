import Mathlib

/-!
STKCraft formal layer: core identities used by the mathlib-backed models.

All theorems below are proved in Lean 4 + mathlib4. The product never links Lean;
this package is a development-time proof artefact (see docs/formal-methods.md).
-/

namespace Stkcraft

/-- Quaternion over the reals, `w + x i + y j + z k`. -/
structure Quat where
  w : ℝ
  x : ℝ
  y : ℝ
  z : ℝ

/-- Hamilton product. -/
@[ext] theorem Quat.ext {a b : Quat} (hw : a.w = b.w) (hx : a.x = b.x) (hy : a.y = b.y) (hz : a.z = b.z) : a = b := by
  cases a
  cases b
  simp_all

def Quat.mul (a b : Quat) : Quat where
  w := a.w * b.w - a.x * b.x - a.y * b.y - a.z * b.z
  x := a.w * b.x + a.x * b.w + a.y * b.z - a.z * b.y
  y := a.w * b.y - a.x * b.z + a.y * b.w + a.z * b.x
  z := a.w * b.z + a.x * b.y - a.y * b.x + a.z * b.w

instance : Mul Quat := ⟨Quat.mul⟩

/-- Quaternion multiplication is associative. -/
theorem quat_mul_assoc (a b c : Quat) : Quat.mul (Quat.mul a b) c = Quat.mul a (Quat.mul b c) := by
  ext <;> simp [Quat.mul] <;> ring

/-- The identity quaternion. -/
def Quat.one : Quat := ⟨1, 0, 0, 0⟩

instance : One Quat := ⟨Quat.one⟩

/-- The identity is a left unit. -/
theorem quat_one_mul (a : Quat) : Quat.mul Quat.one a = a := by
  ext <;> simp [Quat.mul, Quat.one]

/-- The identity is a right unit. -/
theorem quat_mul_one (a : Quat) : Quat.mul a Quat.one = a := by
  ext <;> simp [Quat.mul, Quat.one]

/-- Closed interval on the real line. -/
structure Interval where
  lo : ℝ
  hi : ℝ

/-- Intersection of two intervals. -/
@[ext] theorem Interval.ext {a b : Interval} (hlo : a.lo = b.lo) (hhi : a.hi = b.hi) : a = b := by
  cases a
  cases b
  simp_all

noncomputable def Interval.inter (a b : Interval) : Interval :=
  ⟨max a.lo b.lo, min a.hi b.hi⟩

/-- Interval intersection is commutative. -/
theorem interval_inter_comm (a b : Interval) : a.inter b = b.inter a := by
  ext <;> simp [Interval.inter, max_comm, min_comm]

/-- Union (hull) of two intervals. -/
noncomputable def Interval.union (a b : Interval) : Interval :=
  ⟨min a.lo b.lo, max a.hi b.hi⟩

/-- Interval union is commutative. -/
theorem interval_union_comm (a b : Interval) : a.union b = b.union a := by
  ext <;> simp [Interval.union, max_comm, min_comm]

/-- Kepler's equation in eccentric anomaly form: `M = E - e sin E`. -/
noncomputable def keplerMean (e E : ℝ) : ℝ := E - e * Real.sin E

/-- For zero eccentricity the Kepler equation is the identity. -/
theorem kepler_zero_eccentricity (E : ℝ) : keplerMean 0 E = E := by
  simp [keplerMean]

/-- The Pythagorean identity used by every rotation chain. -/
theorem sin_sq_add_cos_sq (θ : ℝ) : Real.sin θ ^ 2 + Real.cos θ ^ 2 = 1 :=
  Real.sin_sq_add_cos_sq θ

/-- Exponentials add, used by the time-scale and integration derivations. -/
theorem exp_add_real (a b : ℝ) : Real.exp (a + b) = Real.exp a * Real.exp b :=
  Real.exp_add a b

/-- Absolute value is multiplicative on the reals. -/
theorem abs_mul_real (a b : ℝ) : |a * b| = |a| * |b| :=
  abs_mul a b

end Stkcraft
