// One ordered list drives Lean input, output validation and status reporting.
pub(super) const AUDITS: [(&str, &str); 21] = [
    (stkcraft_formats::stk_int::REBASE_LEMMA, INTERVAL_FILE_EPOCH),
    (stkcraft_modules::access::temporal::TEMPORAL_LEMMA, TEMPORAL),
    (stkcraft_modules::access::ANGLE_ACCESS_LEMMA, ANGLE_ACCESS),
    (stkcraft_modules::propagation::lunisolar::LIGHTING_LEMMA, EARTH_LIGHTING),
    (stkcraft_modules::access::LIGHTING_ACCESS_LEMMA, LIGHTING_ACCESS),
    ("Stkcraft.module_orbit_residual", ORBIT_RESIDUAL),
    ("Stkcraft.module_epoch", EPOCH),
    ("Stkcraft.module_lsk", LSK),
    ("Stkcraft.module_dut1", DUT1),
    ("Stkcraft.module_spk", RECORDS),
    ("Stkcraft.module_fold", FOLD),
    ("Stkcraft.module_window", WINDOW),
    ("Stkcraft.module_drag", DRAG),
    ("Stkcraft.module_environment", ENVIRONMENT),
    ("Stkcraft.module_harmonic", HARMONIC),
    ("Stkcraft.module_lunisolar", LUNISOLAR),
    ("Stkcraft.module_gfz", GFZ),
    ("Stkcraft.module_probes", PROBES),
    (stkcraft_modules::time::julian::THEOREM, JULIAN),
    (stkcraft_modules::time::bulletin::THEOREM, EOP_SUPPORT),
    (stkcraft_modules::time::tle::THEOREM, TLE_EPOCH),
];

// File and scenario origins are absolute TAI nanoseconds. UTC decoding
// and the binary64 round-trip guard remain separate Rust obligations.
const INTERVAL_FILE_EPOCH: &str = r"
namespace Stkcraft
theorem interval_file_epoch (file project a b t : ℤ) :
    project + (file + a - project) = file + a ∧
    (file + b - project) - (file + a - project) = b - a ∧
    ((file + a ≤ t ∧ t < file + b) ↔
      file + a - project ≤ t - project ∧ t - project < file + b - project) := by
  omega
end Stkcraft
";

// Membership after intersection and exclusion, and inclusive duration
// thresholds on signed TAI ticks. The geometry search is outside this scope.
const TEMPORAL: &str = r"
namespace Stkcraft
theorem access_temporal (a b c d t lo hi : ℤ) :
    ((a ≤ t ∧ t < b) ∧ (c ≤ t ∧ t < d) ↔ max a c ≤ t ∧ t < min b d) ∧
    ((a ≤ t ∧ t < b) ∧ ¬ (c ≤ t ∧ t < d) ↔
      (a ≤ t ∧ t < min b c) ∨ (max a d ≤ t ∧ t < b)) ∧
    (lo ≤ b - a ∧ b - a ≤ hi ↔ a + lo ≤ b ∧ b ≤ a + hi) := by
  simp only [max_le_iff, lt_min_iff]
  omega
end Stkcraft
";

// Degrees over the reals. This covers lifting a north-crossing sector
// and splitting a linear interval, not the numerical state or search.
const ANGLE_ACCESS: &str = r"
namespace Stkcraft
theorem angle_access (lo hi x a b : ℝ) (hlo : 0 ≤ hi) (hhi : lo ≤ 360)
    (_wrap : hi < lo) (hx : 0 ≤ x) (hx' : x < 360) :
    ((lo ≤ x ∨ x ≤ hi) ↔
      (lo ≤ x ∧ x ≤ hi + 360) ∨ (lo ≤ x + 360 ∧ x + 360 ≤ hi + 360)) ∧
    ((a ≤ x ∧ x ≤ b) ↔ ¬(x < a ∨ b < x)) := by
  constructor
  · constructor
    · rintro (h | h)
      · exact Or.inl ⟨h, by linarith⟩
      · exact Or.inr ⟨by linarith, by linarith⟩
    · rintro (h | h)
      · exact Or.inl h.1
      · exact Or.inr (by linarith [h.2])
  · rw [not_or, not_lt, not_lt]
end Stkcraft
";

// With Earth in front, a positive solar semi-angle separates the two
// full phases. The middle condition includes annular overlap.
const EARTH_LIGHTING: &str = r"
namespace Stkcraft

theorem earth_lighting (a b c : ℝ) (ha : 0 < a) :
    (a + b ≤ c ↔ a ≤ c - b) ∧
    (a + c ≤ b ↔ c - b ≤ -a) ∧
    (¬ (a + b ≤ c) ∧ ¬ (a + c ≤ b) ↔ -a < c - b ∧ c - b < a) ∧
    ¬ (a + b ≤ c ∧ a + c ≤ b) ∧
    (c = b → c < a + b ∧ b < a + c) := by
  refine ⟨?_, ?_, ?_, ?_, ?_⟩
  · constructor <;> intro h <;> linarith
  · constructor <;> intro h <;> linarith
  · simp only [not_le]
    constructor <;> rintro ⟨h, k⟩ <;> constructor <;> linarith
  · rintro ⟨h, k⟩
    linarith
  · intro h
    constructor <;> linarith

end Stkcraft
";

// The local horizon is the zero of the signed clearance. The three
// two-phase choices are exact complements only with consistent contacts.
const LIGHTING_ACCESS: &str = r"
namespace Stkcraft

theorem lighting_access (a h b : ℝ) (ha : 0 < a) :
    (a + b ≤ b + h ↔ a ≤ h) ∧
    (a + (b + h) ≤ b ↔ h ≤ -a) ∧
    ((-a < h ∧ h < a) ∨ a ≤ h ↔ ¬ h ≤ -a) ∧
    ((-a < h ∧ h < a) ∨ h ≤ -a ↔ ¬ a ≤ h) ∧
    (h ≤ -a ∨ a ≤ h ↔ ¬ (-a < h ∧ h < a)) ∧
    (h = 0 → -a < h ∧ h < a) := by
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_⟩
  · constructor <;> intro t <;> linarith
  · constructor <;> intro t <;> linarith
  · constructor
    · rintro (⟨hl, _⟩ | hr) he <;> linarith
    · intro t
      exact (lt_or_ge h a).imp_left (fun u => ⟨lt_of_not_ge t, u⟩)
  · constructor
    · rintro (⟨_, hr⟩ | hl) he <;> linarith
    · intro t
      exact (lt_or_ge (-a) h).imp_left (fun u => ⟨u, lt_of_not_ge t⟩)
  · constructor
    · rintro (hl | hr) ⟨t, u⟩ <;> linarith
    · intro t
      exact or_iff_not_imp_left.mpr (fun u => le_of_not_gt (fun v => t ⟨lt_of_not_ge u, v⟩))
  · intro t
    constructor <;> linarith

end Stkcraft
";

// The Rust verifier subtracts and squares the integer coefficients before rounding.
// u is the shared positive unit. This statement assumes correctly decoded operands.
const ORBIT_RESIDUAL: &str = r"
namespace Stkcraft

theorem module_orbit_residual (x y z limit : ℤ) (u : ℝ)
    (hu : 0 < u) (hl : 0 < limit) :
    Real.sqrt (((x : ℝ) * u)^2 + ((y : ℝ) * u)^2 + ((z : ℝ) * u)^2) < (limit : ℝ) * u ↔
      x^2 + y^2 + z^2 < limit^2 := by
  have hp : (0 : ℝ) < limit := by exact_mod_cast hl
  rw [Real.sqrt_lt (by positivity) (mul_pos hp hu).le, mul_pow, mul_pow, mul_pow, mul_pow,
      ← add_mul, ← add_mul, mul_lt_mul_right (sq_pos_of_pos hu)]
  norm_cast

end Stkcraft
";

const TLE_EPOCH: &str = r"
namespace Stkcraft

-- The ordinal has already been normalized by the Gregorian calendar.
-- This covers integer arithmetic only, before any binary64 projection.
theorem module_tle_epoch (yy day t : ℕ) (hy : yy < 100)
    (hd : 1 ≤ day) (hu : day ≤ 366) (ht : t < 100000000) :
    let year := if yy ≥ 57 then 1900 + yy else 2000 + yy
    let n := day * 100000000 + t
    let ns := t * 864000
    1957 ≤ year ∧ year ≤ 2056 ∧ year % 100 = yy ∧
    n < 68719476736 ∧ n / 100000000 = day ∧ n % 100000000 = t ∧
    ns < 86400000000000 ∧ ns / 864000 = t ∧
    (100000000 - t) * 864000 + ns = 86400000000000 := by
  dsimp
  split <;> omega

end Stkcraft
";

const EOP_SUPPORT: &str = r"
namespace Stkcraft

-- On a bracket with distinct ends, a forecast matters precisely when
-- its interpolation weight is nonzero. Apply to each column independently.
def supportFlag (tick width : ℕ) (left right : Bool) : Bool :=
  if tick = 0 then left else if tick = width then right else left || right

theorem module_eop_support (tick width : ℕ) (hw : 0 < width) (ht : tick ≤ width)
    (p q u v allow : Bool) :
    let pm := supportFlag tick width p q
    let ut := supportFlag tick width u v
    (pm = true ↔ (0 < width - tick ∧ p = true) ∨ (0 < tick ∧ q = true)) ∧
    (ut = true ↔ (0 < width - tick ∧ u = true) ∨ (0 < tick ∧ v = true)) ∧
    ((allow || !(pm || ut)) = true ↔
      allow = true ∨ ((tick < width → p = false ∧ u = false) ∧ (0 < tick → q = false ∧ v = false))) := by
  by_cases hz : tick = 0
  · subst tick
    simp [supportFlag, hw]
  by_cases he : tick = width
  · subst tick
    simp [supportFlag, hw, Nat.ne_of_gt hw]
  have hi : tick < width := lt_of_le_of_ne ht he
  have hp : 0 < tick := Nat.pos_of_ne_zero hz
  have hs : 0 < width - tick := by omega
  simp [supportFlag, hz, he, hs, hi, hp]
  tauto

end Stkcraft
";

const JULIAN: &str = r"
namespace Stkcraft

-- One unit of the nine-digit display is 86,400 ns.
def dayTicks (ns : ℤ) : ℤ :=
  let q := ns / 86400
  let r := ns % 86400
  if 43200 < r ∨ (r = 43200 ∧ q % 2 = 1) then q + 1 else q

theorem module_julian (jdn ns : ℤ) (h : 0 ≤ ns ∧ ns < 86400000000000) :
    let t := dayTicks ns
    let jd := jdn * 1000000000 - 500000000 + t
    let mjd := (jdn - 2400001) * 1000000000 + t
    (0 ≤ t ∧ t ≤ 1000000000) ∧
    -43200 ≤ ns - t * 86400 ∧ ns - t * 86400 ≤ 43200 ∧
    (ns % 86400 = 43200 → t % 2 = 0) ∧
    jd - mjd = 2400000500000000 ∧
    (t = 1000000000 ↔ 86399999956800 ≤ ns) := by
  dsimp [dayTicks]
  split <;> omega
end Stkcraft
";

// True means coincident. Count a repeated filter for every directed ray.
// This does not prove which physical rays the search actually observed.
const PROBES: &str = r"
namespace Stkcraft
def probeWork (copies : ℕ) : List Bool → ℕ
| [] => 0
| same :: rest => (if same then 0 else copies) + probeWork copies rest

theorem module_probes (samples : List Bool) (copies : ℕ) :
    probeWork copies samples = (samples.length - (samples.filter id).length) * copies ∧
    (samples.filter id).length ≤ samples.length := by
  induction samples with
  | nil => simp [probeWork]
  | cons same rest ih =>
    obtain ⟨work, bounded⟩ := ih
    cases same
    · have step : rest.length + 1 - (rest.filter id).length =
          (rest.length - (rest.filter id).length) + 1 := by omega
      simp [probeWork, work, step, Nat.add_mul, Nat.add_comm copies]
      omega
    · simp [probeWork, work]
      exact Nat.succ_le_succ bounded
end Stkcraft
";

// UTC bins, disjoint Ap lags, centred calendar window and unit conversions.
// No claim about the supplied measurements, solar ephemeris or binary64.
const GFZ: &str = r"
theorem Stkcraft.module_gfz (s i j : ℤ) (flux a b gha east turn : ℝ)
    (hs : 0 ≤ s ∧ s < 86400) (hi : 0 ≤ i ∧ i < 8) (ht : 0 < turn) :
    (0 ≤ s / 10800 ∧ s / 10800 < 8 ∧
      s / 10800 * 10800 ≤ s ∧ s < (s / 10800 + 1) * 10800) ∧
    (12 ≤ 3*(4+i) ∧ 3*(4+i) ≤ 33 ∧ 36 ≤ 3*(12+i) ∧ 3*(12+i) ≤ 57) ∧
    (0 ≤ j ∧ j < 81 ↔ -40 ≤ j-40 ∧ j-40 ≤ 40) ∧
    flux / 81 * 81 = flux ∧ (a / 8 + b / 8) * 8 = a + b ∧
    12 + (gha + turn + east) * 24 / turn =
      12 + (gha + east) * 24 / turn + 24 := by
  refine ⟨by omega, by omega, by omega, by ring, by ring, ?_⟩
  field_simp [ne_of_gt ht]
  ring
";

// One component of the differential attraction and the inverse-square
// pressure conversion. No ephemeris, shadow or floating-point claim.
const LUNISOLAR: &str = r"
theorem Stkcraft.module_lunisolar (x y mu q u b d au r p : ℝ)
    (hb : 0 < b) (hu : 0 < u) (hr : 0 < r)
    (hq : q = u ^ 2 - 1) (hd : d = b * u) :
    mu * ((-q * (1 + u + u^2) / (1 + u)) * x - y) / d^3 =
      mu * ((x - y) / d^3 - x / b^3) ∧
    p * (au / r)^2 / 1000 * r^2 = p * au^2 / 1000 := by
  have hk : -q * (1 + u + u^2) / (1 + u) = 1 - u^3 := by
    apply (div_eq_iff (by linarith : (1 + u) ≠ 0)).mpr
    rw [hq]
    ring
  rw [hk, hd]
  constructor
  · field_simp
    ring
  · field_simp
    ring
";

// One normalized potential term along a dimensionless displacement d.
// a is inverse radius normalized at the sample, dr = dot(u,d).
// Assumes the angular derivative in the tangent direction d - u*dr.
// No claim about EGM96 data, frame rotations, roundoff or propagation.
const HARMONIC: &str = r"
theorem Stkcraft.module_harmonic (n : ℕ) (a f : ℝ → ℝ)
    (x y z dx dy dz gx gy gz dr : ℝ)
    (hr : dr = x*dx + y*dy + z*dz)
    (ha0 : a 0 = 1) (ha : HasDerivAt a (-dr) 0)
    (hf : HasDerivAt f (gx*(dx - x*dr) + gy*(dy - y*dr) + gz*(dz - z*dr)) 0) :
    let radial := x*gx + y*gy + z*gz + (n + 1 : ℝ) * f 0
    HasDerivAt (fun t => a t ^ (n+1) * f t)
      ((gx - x*radial)*dx + (gy - y*radial)*dy + (gz - z*radial)*dz) 0 := by
  dsimp
  convert (ha.pow (n+1)).mul hf using 1
  simp only [ha0, one_pow, Nat.cast_add, Nat.cast_one, hr]
  ring
";

// Exact epoch transport only. The astronomical source for the offset and
// the provider's calendar algorithms need their own evidence.
pub(super) const EPOCH: &str = r"
theorem Stkcraft.module_epoch (s n : ℤ)
    (hs : -9007199254740991 ≤ s ∧ s ≤ 9007199254740991)
    (hn : 0 ≤ n ∧ n < 1000000000) :
    let t := s + 32
    (-9223372036854775808 : ℤ) ≤ t ∧ t ≤ 9223372036854775807 ∧
    t - 32 = s ∧
    (t * 1000000000 + n) % 1000000000 = n ∧
    t * 1000000000 + n - (s * 1000000000 + n) = 32000000000 := by
  dsimp
  omega
";

// Effective dates are distinct UTC midnights. For either sign of a
// one-second offset step, the corresponding TAI instants remain ordered.
const LSK: &str = r"
theorem Stkcraft.module_lsk (a b x y : ℤ) (days : a < b)
    (jump : y - x = 1 ∨ y - x = -1) :
    let t0 := a * 86400 + x
    let t1 := b * 86400 + y
    t0 < t1 ∧ t1 - t0 = (b - a) * 86400 + (y - x) ∧
      (b = a + 1 → t1 - t0 = 86401 ∨ t1 - t0 = 86399) := by
  dsimp
  omega
";

// DUT1 = UT1 - UTC, d = TAI - UTC. Compare linear interpolation of
// UT1 - TAI with the provider's translation to the offset at the query.
// On an interior interval between consecutive midnights d = d0.
pub(super) const DUT1: &str = r"
theorem Stkcraft.module_dut1 (u v d0 d1 d f : ℝ) :
    let l := u + (d - d0)
    let r := v + (d - d1)
    (l + f * (r - l) - d = (1 - f) * (u - d0) + f * (v - d1)) ∧
    (d = d0 → l + f * (r - l) = u + f * (v - u - (d1 - d0))) := by
  dsimp
  constructor
  · ring
  · intro h
    rw [h]
    ring
";

// Native SPK selection. Window safety and bracket inclusion at the endpoints.
// The degree-one tangent has the prescribed value and derivative at its node.
pub(super) const WINDOW: &str = r"
theorem Stkcraft.module_window (n w k : ℕ) (hw : 1 ≤ w) (hn : w ≤ n) (hk : k < n)
    (a b t y v : ℝ) (ha : a ≤ t) (hb : t ≤ b) :
    let start := min (k - (w - 1) / 2) (n - w)
    start ≤ k ∧ k < start + w ∧ start + w ≤ n ∧
    (2 ≤ w → k + 1 < n → k + 1 < start + w) ∧
    (t - a = b - t → ¬ |t - a| < |b - t|) ∧
    (y + v * (a - a) = y) ∧
    HasDerivAt (fun u => y + v * (u - a)) v t := by
  dsimp
  refine ⟨by omega, by omega, by omega, ?_, ?_, by ring, ?_⟩
  · intro _ _
    omega
  · rw [abs_of_nonneg (sub_nonneg.mpr ha), abs_of_nonneg (sub_nonneg.mpr hb)]
    exact fun h => not_lt.mpr h.ge
  · convert ((((hasDerivAt_id' t).sub_const a).const_mul v).const_add y) using 1
    ring
";

// Equatorial WGS84 branch. A meridian foot (x,z) satisfies the ellipse
// constraint below. The squared distance is a shifted positive quadratic.
// When the vertex lies inside the equator the two signs of z tie.
pub(super) const FOLD: &str = r"
theorem Stkcraft.module_fold (a p e x z : ℝ) (_ha : 0 < a)
    (he : 0 < e) (he1 : e < 1) (hp : 0 ≤ p)
    (hs : z^2 = (1-e)*(a^2-x^2)) :
    ((p-x)^2 + z^2 = e*(x-p/e)^2 + (1-e)*(a^2-p^2/e)) ∧
    ((p-x)^2 + z^2 = (p-x)^2 + (-z)^2) ∧
    (p < a*e → x = p/e → z ≠ 0 ∧ (p-x)^2 + z^2 < (p-a)^2) ∧
    (p > a*e ↔ p-a > -(a*(1-e))) := by
  have hne := ne_of_gt he
  refine ⟨?_, ?_, ?_, ?_⟩
  · rw [hs]
    field_simp
    ring
  · ring
  · intro hi hv
    have hxa : x < a := by rw [hv]; exact (div_lt_iff he).mpr hi
    have hx : 0 ≤ x := by rw [hv]; exact div_nonneg hp he.le
    have hpos : 0 < z^2 := by
      rw [hs]
      exact mul_pos (sub_pos.mpr he1) (by nlinarith)
    have hpx : p = e*x := by
      rw [hv]
      field_simp
      ring
    constructor
    · intro hz
      rw [hz] at hpos
      norm_num at hpos
    · have hdiff : 0 < e * (a-x)^2 := mul_pos he (pow_pos (sub_pos.mpr hxa) 2)
      rw [hs,hpx]
      linarith
  · constructor <;> intro h <;> linarith
";

// Real-valued UTC year fraction, fixed-stencil domain, and SI unit
// identities. No claim about model physics or binary floating point.
pub(super) const ENVIRONMENT: &str = r"
theorem Stkcraft.module_environment (y day days sec lo hi e v f : ℝ)
    (hday : 0 ≤ day) (hend : day + 1 ≤ days)
    (hs : 0 ≤ sec) (hs' : sec < 86400) :
    (y ≤ y + (day + sec / 86400) / days ∧
     y + (day + sec / 86400) / days < y + 1) ∧
    ((lo ≤ e - 1/1000 ∧ e + 1/1000 ≤ hi) ↔
     (lo + 1/1000 ≤ e ∧ e ≤ hi - 1/1000)) ∧
    v * 1000000000 / 1000000000 = v ∧
    f * 100 * 100 = f * 10000 := by
  have hd : 0 < days := by linarith
  refine ⟨⟨?_, ?_⟩, ?_, by ring, by ring⟩
  · exact le_add_of_nonneg_right (by positivity)
  · have h : (day + sec / 86400) / days < 1 := (div_lt_iff hd).mpr (by linarith)
    linarith
  · constructor <;> intro h <;> constructor <;> linarith [h.1,h.2]
";

// Component-wise SI conversion and work against the atmosphere-relative
// velocity. No claims about observational inputs, model fidelity or RK error.
pub(super) const DRAG: &str = r"
theorem Stkcraft.module_drag (rho cd a m s x y z err tol : ℝ)
    (hr : 0 ≤ rho) (hc : 0 ≤ cd) (ha : 0 ≤ a) (hm : 0 < m)
    (hs : 0 ≤ s) (ht : 0 < tol) :
    (- (1/2:ℝ) * rho * cd * (a / m) * (1000 * s) * (1000 * x)) / 1000 =
      (-500 * rho * cd * (a / m) * s) * x ∧
    (let k := -500 * rho * cd * (a / m) * s
     k*x*x + k*y*y + k*z*z ≤ 0) ∧
    (err / tol ≤ 1 ↔ err ≤ tol) := by
  refine ⟨by ring, ?_, ?_⟩
  · dsimp
    have h : 0 ≤ 500 * rho * cd * (a / m) * s * (x^2 + y^2 + z^2) := by positivity
    linarith
  · rw [div_le_iff ht, one_mul]
";

// Selected SPK records. Real-arithmetic derivative steps only, without
// asserting that file layout, window selection or binary64 is certified.
pub(super) const RECORDS: &str = r"
theorem Stkcraft.module_spk (f g : ℝ → ℝ) (x p q c a b m r : ℝ)
    (hf : HasDerivAt f p x) (hg : HasDerivAt g q x)
    (hab : a < b) (hr : 0 < r) :
    HasDerivAt (fun t => c + (2 * t * f t - g t))
      (2 * f x + p * (2 * x) - q) x ∧
    HasDerivAt (fun t => c + (t * f t - g t))
      (f x + x * p - q) x ∧
    HasDerivAt (fun t => f ((t - m) / r)) (p / r) (m + r * x) ∧
    ((x - b) * f x + (a - x) * g x) / (a - b) =
      ((b - x) * f x + (x - a) * g x) / (b - a) ∧
    HasDerivAt (fun t => ((b - t) * f t + (t - a) * g t) / (b - a))
      (((b - x) * p + (x - a) * q + (g x - f x)) / (b - a)) x := by
  have hx : HasDerivAt (fun t : ℝ => t) 1 x := hasDerivAt_id' x
  have hne : b - a ≠ 0 := sub_ne_zero.mpr (ne_of_gt hab)
  have hr' : r ≠ 0 := ne_of_gt hr
  refine ⟨?_, ?_, ?_, ?_, ?_⟩
  · convert ((((hx.const_mul 2).mul hf).sub hg).const_add c) using 1
    ring
  · convert (((hx.mul hf).sub hg).const_add c) using 1
    ring
  · have he : (m + r * x - m) / r = x := by
      field_simp
      ring
    have h : HasDerivAt f p ((m + r * x - m) / r) := by
      rw [he]
      exact hf
    convert h.comp (m + r * x) (((hasDerivAt_id' (m + r * x)).sub_const m).div_const r)
      using 1
    ring
  · apply (div_eq_div_iff (sub_ne_zero.mpr (ne_of_lt hab)) hne).mpr
    ring
  · convert ((((hx.const_sub b).mul hf).add ((hx.sub_const a).mul hg)).div_const (b - a))
      using 1
    ring
";
