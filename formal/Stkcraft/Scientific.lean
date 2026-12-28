import Stkcraft.Basic

/- Scoped real-arithmetic results. Each entry names a registry formula, the
   proposition checked here and the remaining proof obligations. -/
namespace Stkcraft

-- formula frames.geodetic.motion
-- scope Local curvature rates and normal-foot velocity recover the ENU components at height.
-- open Differentiability of the WGS84 chart, polar limits, heading branches and floating-point error.
theorem foot_rates (m n h c e v : ℝ) (hm : m + h ≠ 0) (hn : n + h ≠ 0) (hc : c ≠ 0) :
    let dφ := v / (m + h)
    let dLon := e / ((n + h) * c)
    (m + h) * dφ = v ∧ (n + h) * c * dLon = e ∧
    (m * dφ)^2 + (n * c * dLon)^2 = (m * v / (m + h))^2 + (n * e / (n + h))^2 := by
  dsimp
  refine ⟨?_, ?_, ?_⟩ <;> field_simp <;> ring

-- For the normal displacement h, the dimensionless multiplier is t = h/N.
-- Squared meridian coordinates make the argument independent of hemisphere.
private theorem meridian_drop (w a b : ℝ) (hw : 0 < w) (ha : 0 < a) (hab : a < b) :
    w^2/b^2 < w^2/a^2 :=
  div_lt_div_of_pos_left (by positivity) (by positivity) (by nlinarith)

-- formula frames.geodetic.inverse
-- scope Exact fixed direction recovers height and meridian coordinates. The ellipsoid normal multiplier is unique on the regular branch t > -q.
-- open Existence and convergence of the finite iteration, floating-point rounding and azimuth at a pole.
theorem geodetic_inverse (p z q n c s r : ℝ)
    (hp : p = r*c) (hz : z + (1-q)*n*s = r*s) (hc : c^2+s^2 = 1)
    (hq : 0 < q) (hb : q ≤ 1) (hpos : p ≠ 0 ∨ z ≠ 0) :
    (p*c + z*s - n*(c^2+q*s^2) = r-n ∧ p = (n+(r-n))*c ∧ z = (q*n+(r-n))*s) ∧
    ∀ t u : ℝ, 0 < q+t → 0 < q+u →
      p^2/(1+t)^2 + q*(z^2/(q+t)^2) = p^2/(1+u)^2 + q*(z^2/(q+u)^2) → t = u := by
  constructor
  · refine ⟨?_, ?_, ?_⟩
    · linear_combination c * hp + s * hz + (r-n) * hc
    · rewrite [hp]; ring
    · linear_combination hz
  have drop : ∀ a b : ℝ, 0 < q+a → a < b →
      p^2/(1+b)^2 + q*(z^2/(q+b)^2) < p^2/(1+a)^2 + q*(z^2/(q+a)^2) := by
    intro a b ha hab
    have pa : 0 < 1+a := by linarith
    have hp' : p^2/(1+b)^2 ≤ p^2/(1+a)^2 := by
      by_cases h : p = 0
      · simp [h]
      simpa using (meridian_drop |p| (1+a) (1+b) (abs_pos.mpr h) pa (by linarith)).le
    have hz' : z^2/(q+b)^2 ≤ z^2/(q+a)^2 := by
      by_cases h : z = 0
      · simp [h]
      simpa using (meridian_drop |z| (q+a) (q+b) (abs_pos.mpr h) ha (by linarith)).le
    rcases hpos with h|h
    · have hp'' : p^2/(1+b)^2 < p^2/(1+a)^2 := by
        simpa using meridian_drop |p| (1+a) (1+b) (abs_pos.mpr h) pa (by linarith)
      exact add_lt_add_of_lt_of_le hp'' (mul_le_mul_of_nonneg_left hz' hq.le)
    · have hz'' : z^2/(q+b)^2 < z^2/(q+a)^2 := by
        simpa using meridian_drop |z| (q+a) (q+b) (abs_pos.mpr h) ha (by linarith)
      exact add_lt_add_of_le_of_lt hp' (mul_lt_mul_of_pos_left hz'' hq)
  intro t u ht hu eq
  exact le_antisymm (le_of_not_gt fun h => (drop u t hu h).ne eq)
    (le_of_not_gt fun h => (drop t u ht h).ne eq.symm)

-- formula frames.geodetic.wgs84
-- scope The normal foot lies on the oblate ellipsoid and projecting the displacement recovers signed height.
-- open Forward trigonometry and floating-point rounding. Inversion has a separate record.
theorem normal_foot (n a q c s h : ℝ) (hc : c^2 + s^2 = 1)
    (hn : n^2 * (c^2 + q * s^2) = a^2) :
    q * (n * c)^2 + (n * q * s)^2 = q * a^2 ∧
    ((n+h)*c - n*c)*c + ((n*q+h)*s - n*q*s)*s = h := by
  constructor
  · rw [← hn]; ring
  · linear_combination h * hc

-- formula frames.geodetic.spheroid
-- scope The three-dimensional foot obeys the spheroid equation and its normal displacement projects to signed height for any longitude.
-- open Positive axis selection, geodetic trigonometry, rotation, provider implementation and binary64 arithmetic.
theorem spheroid_site (n a q c s u v h : ℝ) (hc : c^2 + s^2 = 1)
    (hu : u^2 + v^2 = 1) (hn : n^2 * (c^2 + q * s^2) = a^2) :
    q * ((n*c*u)^2 + (n*c*v)^2) + (n*q*s)^2 = q*a^2 ∧
    ((n+h)*c*u - n*c*u)*(c*u) + ((n+h)*c*v - n*c*v)*(c*v) +
      ((n*q+h)*s - n*q*s)*s = h := by
  obtain ⟨foot, height⟩ := normal_foot n a q c s h hc hn
  constructor
  · rw [show (n*c*u)^2 + (n*c*v)^2 = (n*c)^2 by linear_combination (n*c)^2 * hu]
    exact foot
  · calc
      _ = ((n+h)*c - n*c)*c + ((n*q+h)*s - n*q*s)*s := by
        linear_combination (h*c^2) * hu
      _ = h := height

-- formula frames.rotation.enu
-- scope For unit trigonometric pairs the east and north rows are orthonormal and their cross product is the up row.
-- open Site selection, latitude type, meridian convention at poles, trigonometric evaluation and binary64 arithmetic.
theorem local_enu (s c u v : ℝ) (hlat : s^2+c^2=1) (hlon : u^2+v^2=1) :
    (-u)^2 + v^2 = 1 ∧ (-s*v)^2 + (-s*u)^2 + c^2 = 1 ∧
    (-u)*(-s*v) + v*(-s*u) = 0 ∧
    v*c = c*v ∧ -(-u*c) = c*u ∧ (-u)*(-s*u) - v*(-s*v) = s := by
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_⟩
  · linear_combination hlon
  · linear_combination s^2 * hlon + hlat
  · ring
  · ring
  · ring
  · linear_combination s * hlon

-- formula frames.rotation.quaternion
-- scope For a real unit quaternion the four diagonal recovery expressions are four times the squared components and at least one is at least one.
-- open Off-diagonal recovery, input validation, sign at half turns, provider implementation, normalization and binary64 arithmetic.
theorem rotation_quaternion (w x y z : ℝ) (h : w^2 + x^2 + y^2 + z^2 = 1) :
    let a := 1 - 2*(y^2 + z^2)
    let b := 1 - 2*(x^2 + z^2)
    let c := 1 - 2*(x^2 + y^2)
    let t := a + b + c
    1+t = 4*w^2 ∧ 1-t+2*a = 4*x^2 ∧ 1-t+2*b = 4*y^2 ∧ 1-t+2*c = 4*z^2 ∧
    (1 ≤ 1+t ∨ 1 ≤ 1-t+2*a ∨ 1 ≤ 1-t+2*b ∨ 1 ≤ 1-t+2*c) := by
  dsimp
  refine ⟨?_, ?_, ?_, ?_, ?_⟩
  · linarith
  · ring
  · ring
  · ring
  · by_contra hbad
    push_neg at hbad
    rcases hbad with ⟨ha, hb, hc, hd⟩
    linarith

-- formula frames.rotation.compose
-- scope Associativity of Hamilton composition before normalization.
-- open Component order at the Rust boundary, normalization and finite precision.
theorem hamilton_associative (a b c : Quat) :
    Quat.mul (Quat.mul a b) c = Quat.mul a (Quat.mul b c) := by exact quat_mul_assoc a b c

-- formula frames.precession.iau2006
-- scope Each passive two-axis rotation preserves squared length for every precession angle.
-- open Precession polynomial coefficients, rotation order, epoch conversion and matrix evaluation.
theorem passive_length (x y t : ℝ) :
    (x * Real.cos t + y * Real.sin t)^2 + (y * Real.cos t - x * Real.sin t)^2 = x^2+y^2 := by
  linear_combination (x^2+y^2) * Real.sin_sq_add_cos_sq t

-- formula frames.precession.angles
-- scope P03 equatorial angles in arcseconds equal the nested integer polynomials scaled by ten billion for every real Julian century argument.
-- open Physical range of the fitted coefficients, conversion to radians, TT input and evaluation in binary64.
theorem p03_angles (t : ℝ) :
    2.650545 + 2306.083227*t + 0.2988499*t^2 + 0.01801828*t^3 - 0.000005971*t^4 - 0.0000003173*t^5 =
      (26505450000+t*(23060832270000+t*(2988499000+t*(180182800+t*(-59710-t*3173)))))/10000000000 ∧
    -2.650545 + 2306.077181*t + 1.0927348*t^2 + 0.01826837*t^3 - 0.000028596*t^4 - 0.0000002904*t^5 =
      (-26505450000+t*(23060771810000+t*(10927348000+t*(182683700+t*(-285960-t*2904)))))/10000000000 ∧
    2004.191903*t - 0.4294934*t^2 - 0.04182264*t^3 - 0.000007089*t^4 - 0.0000001274*t^5 =
      t*(20041919030000+t*(-4294934000+t*(-418226400+t*(-70890-t*1274))))/10000000000 := by
  refine ⟨?_, ?_, ?_⟩ <;> ring

-- formula frames.obliquity.iau2006
-- scope P03 mean obliquity in arcseconds equals the scaled nested polynomial with integer coefficients for every real Julian century argument.
-- open Fit error and range, TT conversions, binary64 coefficients and rounding to radians.
theorem p03_obliquity (t : ℝ) :
    84381.406 - 46.836769*t - 0.0001831*t^2 + 0.00200340*t^3 - 0.000000576*t^4 - 0.0000000434*t^5 =
      (843814060000000+t*(-468367690000+t*(-1831000+t*(20034000+t*(-5760-t*434)))))/10000000000 := by
  ring

-- formula frames.equinoxes.principal
-- scope Orthogonal projection of longitude nutation conserves squared displacement and bounds the classical equinox term.
-- open Complementary terms, choice of nutation series, angular conventions and floating-point rounding.
theorem equinox_projection (d ε : ℝ) :
    (d * Real.cos ε)^2 + (d * Real.sin ε)^2 = d^2 ∧ |d * Real.cos ε| ≤ |d| := by
  constructor
  · linear_combination d^2 * Real.sin_sq_add_cos_sq ε
  · rw [abs_mul]
    exact mul_le_of_le_one_right (abs_nonneg d) (Real.abs_cos_le_one ε)

-- formula frames.bias.j2000
-- scope The passive R1 R2 R3 frame-bias chain preserves squared length for every real input vector.
-- open Direction, sign and adopted bias values against IERS, binary64 evaluation and matrix assembly.
theorem frame_bias_length (x y z a b c : ℝ) :
    let u := x * Real.cos a + y * Real.sin a
    let v := y * Real.cos a - x * Real.sin a
    let w := z * Real.cos b + u * Real.sin b
    let i := u * Real.cos b - z * Real.sin b
    i^2 + (v * Real.cos c + w * Real.sin c)^2 + (w * Real.cos c - v * Real.sin c)^2 = x^2+y^2+z^2 := by
  intro u v w i
  have h₁ : u^2+v^2 = x^2+y^2 := passive_length x y a
  have h₂ : w^2+i^2 = z^2+u^2 := passive_length z u b
  have h₃ := passive_length v w c
  linear_combination h₁ + h₂ + h₃

-- formula frames.nutation.truncated
-- scope The four longitude terms have a uniform absolute bound in hundredths of an arcsecond.
-- open Argument polynomials, obliquity, series truncation error and coefficients against observations.
theorem longitude_bound (a b c d : ℝ) :
    |-1720 * Real.sin a - 132 * Real.sin b - 23 * Real.sin c + 21 * Real.sin d| ≤ 1896 := by
  rw [abs_le]
  constructor <;> linarith [Real.sin_le_one a, Real.neg_one_le_sin a, Real.sin_le_one b,
    Real.neg_one_le_sin b, Real.sin_le_one c, Real.neg_one_le_sin c, Real.sin_le_one d, Real.neg_one_le_sin d]

-- formula frames.teme.icrf
-- scope The inverse equinox rotation undoes the forward rotation for any correction angle.
-- open Equation of the equinoxes, remaining bias and nutation chain and velocity derivatives.
theorem equinox_inverse (x y s c : ℝ) (h : s^2+c^2=1) :
    (c*x+s*y)*c-(c*y-s*x)*s=x ∧ (c*x+s*y)*s+(c*y-s*x)*c=y := by
  constructor
  · linear_combination x * h
  · linear_combination y * h

-- formula frames.cio.iers2010
-- scope The normalized celestial pole satisfies the coefficient relation used in the pole rotation.
-- open Series evaluation, time scales, polar motion, Earth rotation composition and derivative accuracy.
theorem pole_coefficient (x y z : ℝ) (hz : x^2+y^2+z^2=1) (hp : 0 ≤ z) :
    (x^2+y^2) / (1+z) = 1-z := by
  rw [div_eq_iff (by linarith : 1+z ≠ 0)]
  linarith

-- formula access.range.rate
-- scope Differentiating the squared range identity determines a unique radial rate at positive range.
-- open State and frame derivatives, differentiability at the requested epoch and numerical conditioning.
theorem radial_rate (r d x y z vx vy vz : ℝ) (hr : 0<r)
    (h : 2*r*d=2*x*vx+2*y*vy+2*z*vz) : d=(x*vx+y*vy+z*vz)/r := by
  rw [eq_div_iff hr.ne']
  linarith

-- formula access.aer.localHorizontal
-- scope The azimuth and elevation decomposition gives a unit ENU direction.
-- open Inverse atan2 conventions and zenith handling, local-axis construction and numerical error.
theorem aer_unit (a e : ℝ) :
    (Real.sin a*Real.cos e)^2 + (Real.cos a*Real.cos e)^2 + Real.sin e^2 = 1 := by
  linear_combination (Real.cos e)^2 * Real.sin_sq_add_cos_sq a + Real.sin_sq_add_cos_sq e

-- formula access.aer.localRates
-- scope Radial and azimuthal components reconstruct the planar ENU velocity off the vertical axis.
-- open Elevation derivative, singularity threshold, frame motion and numerical error.
theorem planar_rates (e n u v : ℝ) (h : e^2+n^2 ≠ 0) :
    let d := (e*u+n*v)/(e^2+n^2)
    let a := (n*u-e*v)/(e^2+n^2)
    d*e+a*n=u ∧ d*n-a*e=v := by
  dsimp
  constructor <;> field_simp <;> ring

-- formula access.event.bracket
-- scope The farther endpoint gives the least uniform distance bound for points in an ordered bracket. An exact midpoint halves both subintervals.
-- open Existence and uniqueness of a crossing, sampling completeness, clock conversion and correspondence with Rust integer operations.
theorem event_bracket_radius (l m u : ℝ) (hl : l ≤ m) (hu : m ≤ u) :
    (∀ r : ℝ, max (m-l) (u-m) ≤ r ↔ ∀ x : ℝ, l ≤ x → x ≤ u → |x-m| ≤ r) ∧
    (m = (l+u)/2 → m-l = (u-l)/2 ∧ u-m = (u-l)/2 ∧ max (m-l) (u-m) = (u-l)/2) := by
  constructor
  · intro r
    rw [max_le_iff]
    constructor
    · rintro ⟨left, right⟩ x lx xu
      rw [abs_le]
      constructor <;> linarith
    · intro h
      have ends := le_trans hl hu
      have left := (abs_le.mp (h l le_rfl ends)).1
      have right := (abs_le.mp (h u ends le_rfl)).2
      constructor <;> linarith
  · intro mid
    have left : m-l = (u-l)/2 := by linarith
    have right : u-m = (u-l)/2 := by linarith
    exact ⟨left, right, by rw [left, right, max_self]⟩

-- formula access.window.duration
-- scope For separated ordered brackets, the extreme endpoint differences give attained duration limits, including degenerate brackets.
-- open Event identity, missed windows, clock quantization, Rust correspondence and propagation of model errors.
theorem window_duration_bounds (a b c d : ℝ) (hab : a ≤ b) (hbc : b < c) (hcd : c ≤ d) :
    0 < c-b ∧
    (∀ s t : ℝ, a ≤ s → s ≤ b → c ≤ t → t ≤ d → c-b ≤ t-s ∧ t-s ≤ d-a) ∧
    (∀ l u : ℝ, (∀ s t : ℝ, a ≤ s → s ≤ b → c ≤ t → t ≤ d → l ≤ t-s ∧ t-s ≤ u) →
      l ≤ c-b ∧ d-a ≤ u) := by
  refine ⟨sub_pos.mpr hbc, ?_, ?_⟩
  · intro s t sa sb tc td
    exact ⟨sub_le_sub tc sb, sub_le_sub td sa⟩
  · intro l u h
    exact ⟨(h b c hab le_rfl le_rfl hcd).1, (h a d le_rfl hab hcd le_rfl).2⟩

-- formula access.interval.accumulate
-- scope For ordered integer ticks, duration is additive across a split. Assigning the next positive span to either coverage or gap preserves their sum.
-- open Minute conversion, sorting and member classification, fixed width overflow checks, and correspondence with Rust.
theorem interval_accumulation (a b c origin covered gap : ℤ)
    (hab : a < b) (hbc : b < c) (partition : covered + gap = b - origin) :
    0 < c - b ∧ (b - a) + (c - b) = c - a ∧
    (covered + (c - b)) + gap = c - origin ∧
    covered + (gap + (c - b)) = c - origin ∧
    covered + (c - b) > covered ∧ 0 < c - a := by
  constructor
  · exact sub_pos.mpr hbc
  constructor
  · ring
  constructor
  · linarith
  constructor
  · linarith
  exact ⟨by linarith, sub_pos.mpr (lt_trans hab hbc)⟩

-- formula access.visibility.lineOfSight
-- scope For positive quadratic coefficient the clamped projection minimizes the scaled segment quadratic on the closed unit interval.
-- open Ellipsoid scaling, floating point evaluation, surface allowance and search completeness.
theorem segment_clamped_minimum (a b c : ℝ) (ha : 0 < a) :
    let p := max 0 (min 1 (-b / a))
    0 ≤ p ∧ p ≤ 1 ∧ ∀ t : ℝ, 0 ≤ t → t ≤ 1 →
      a*p^2+2*b*p+c ≤ a*t^2+2*b*t+c := by
  let p := max 0 (min 1 (-b / a))
  refine ⟨le_max_left _ _, max_le zero_le_one (min_le_left _ _), ?_⟩
  intro t h0 h1
  have variational : 0 ≤ (a*p+b)*(t-p) := by
    by_cases left : -b/a ≤ 0
    · have ep : p = 0 := max_eq_left (le_trans (min_le_right _ _) left)
      have hb := (div_le_iff ha).mp left
      rw [ep]
      exact mul_nonneg (by linarith) (by linarith)
    by_cases right : 1 ≤ -b/a
    · have ep : p = 1 := by
        change max 0 (min 1 (-b / a)) = 1
        rw [min_eq_left right, max_eq_right zero_le_one]
      have hb := (le_div_iff ha).mp right
      rw [ep]
      exact mul_nonneg_of_nonpos_of_nonpos (by linarith) (by linarith)
    · have ep : p = -b/a := by
        change max 0 (min 1 (-b / a)) = -b/a
        rw [min_eq_right (le_of_not_ge right), max_eq_right (le_of_not_ge left)]
      have hz : a*p+b = 0 := by rw [ep]; field_simp; ring
      rw [hz, zero_mul]
  change a*p^2+2*b*p+c ≤ a*t^2+2*b*t+c
  nlinarith only [variational, mul_nonneg ha.le (sq_nonneg (t-p))]

-- formula sensor.fov.conic
-- scope The squared transverse and axial components sum to the product of squared direction lengths.
-- open Normalization, atan2 branch, angular rounding, aperture comparison and pointing.
theorem cone_components (x y z u v w : ℝ) :
    (y*w-z*v)^2+(z*u-x*w)^2+(x*v-y*u)^2+(x*u+y*v+z*w)^2 =
      (x^2+y^2+z^2)*(u^2+v^2+w^2) := by ring

-- formula sensor.fov.rectangular
-- scope A projected absolute slope bound at positive depth is equivalent to its two side planes.
-- open Conversion from atan2 to a slope, rear hemisphere and wide-angle conventions.
theorem side_planes (x f k : ℝ) (hf : 0<f) :
    |x|/f ≤ k ↔ - (k*f) ≤ x ∧ x ≤ k*f := by rw [div_le_iff hf, abs_le]

-- formula sensor.pointing.nadir
-- scope The position-velocity cross product is perpendicular to the orbital plane.
-- open Degenerate cases, normalization, handedness and frame and pointing composition.
theorem nadir_normal (x y z u v w : ℝ) :
    x*(y*w-z*v)+y*(z*u-x*w)+z*(x*v-y*u)=0 ∧
    u*(y*w-z*v)+v*(z*u-x*w)+w*(x*v-y*u)=0 := by constructor <;> ring

-- formula num.interp.hermite
-- scope The two-node cubic has the specified values and tangent coefficients at both endpoints.
-- open Divided differences at arbitrary order, node selection and error amplification.
theorem hermite_endpoints (a b u v : ℝ) :
    let p := fun s : ℝ => (2*s^3-3*s^2+1)*a + (s^3-2*s^2+s)*u + (-2*s^3+3*s^2)*b + (s^3-s^2)*v
    let d := fun s : ℝ => (6*s^2-6*s)*a + (3*s^2-4*s+1)*u + (-6*s^2+6*s)*b + (3*s^2-2*s)*v
    p 0=a ∧ p 1=b ∧ d 0=u ∧ d 1=v := by
  dsimp
  constructor
  · ring
  refine ⟨?_, ?_, ?_⟩ <;> ring

-- formula num.interp.lagrange
-- scope Two distinct nodes reproduce any affine polynomial by Lagrange interpolation.
-- open Arbitrary order and node choice, repeated-node rejection and stability.
theorem affine_interpolation (x a b m c : ℝ) (h : a≠b) :
    (m*a+c)*(x-b)/(a-b) + (m*b+c)*(x-a)/(b-a) = m*x+c := by
  have ha : a-b≠0 := sub_ne_zero.mpr h
  have hb : b-a≠0 := sub_ne_zero.mpr h.symm
  field_simp
  ring

-- formula num.integrate.rk4
-- scope The four RK stages give the fourth-degree stability polynomial for a linear autonomous scalar equation.
-- open Nonlinear order conditions, step control, finite arithmetic and stability of the mission system.
theorem rk4_linear (y z : ℝ) :
    let a := z*y
    let b := z*(y+a/2)
    let c := z*(y+b/2)
    let d := z*(y+c)
    y + (a+2*b+2*c+d)/6 = y*(1+z+z^2/2+z^3/6+z^4/24) := by dsimp; ring

-- formula num.root.brent
-- scope A midpoint fallback strictly reduces either side of an ordered real bracket by half.
-- open Sign preservation, interpolation acceptance, termination and rounding at machine resolution.
theorem midpoint_bracket (a b : ℝ) (h : a<b) :
    a<(a+b)/2 ∧ (a+b)/2<b ∧ (a+b)/2-a=(b-a)/2 ∧ b-(a+b)/2=(b-a)/2 := by
  refine ⟨?_,?_,?_,?_⟩ <;> linarith

-- formula orbit.twobody.kepler
-- scope Unique real elliptic root in M ± e. For 0 ≤ M ≤ π the bracket tightens to M through min(π,M+e). A residual with known absolute uncertainty bounds the forward error.
-- open Rounding in argument reduction, trigonometry and evaluation, iteration termination and correspondence of the executable branches.
theorem kepler_solution (e M : ℝ) (h0 : 0 ≤ e) (h1 : e < 1) :
    StrictMono (keplerMean e) ∧
    ∃ E : ℝ, E ∈ Set.Icc (M-e) (M+e) ∧ keplerMean e E = M ∧
      (∀ x, keplerMean e x = M → x = E) ∧
      (0 ≤ M → M ≤ Real.pi → E ∈ Set.Icc M (min Real.pi (M+e))) ∧
      (∀ x, |x-E| ≤ |keplerMean e x - M|/(1-e)) ∧
      ∀ x r δ, |(keplerMean e x - M) - r| ≤ δ → |x-E| ≤ (|r|+δ)/(1-e) := by
  have mono : StrictMono (keplerMean e) := by
    apply strictMono_of_deriv_pos
    intro x
    have hd := (hasDerivAt_id' x).sub ((Real.hasDerivAt_sin x).const_mul e)
    change 0 < deriv (fun y => y - e * Real.sin y) x
    rw [hd.deriv]
    nlinarith [Real.cos_le_one x]
  have cont : Continuous (keplerMean e) := continuous_id.sub (continuous_const.mul Real.continuous_sin)
  have ends : M ∈ Set.Icc (keplerMean e (M-e)) (keplerMean e (M+e)) := by
    constructor
    · unfold keplerMean
      nlinarith [Real.neg_one_le_sin (M-e)]
    · unfold keplerMean
      nlinarith [Real.sin_le_one (M+e)]
  obtain ⟨E, hr, he⟩ := intermediate_value_Icc (show M-e ≤ M+e by linarith) cont.continuousOn ends
  refine ⟨mono, E, hr, he, fun x hx => mono.injective (hx.trans he.symm), ?_, ?_⟩
  · intro hm hp
    constructor
    · apply mono.le_iff_le.mp
      rw [he]
      exact sub_le_self M (mul_nonneg h0 (Real.sin_nonneg_of_nonneg_of_le_pi hm hp))
    · refine le_min ?_ hr.2
      apply mono.le_iff_le.mp
      rw [he]
      simpa [keplerMean, Real.sin_pi] using hp
  have slow : Monotone (fun y : ℝ => y - Real.sin y) := by
    apply monotone_of_hasDerivAt_nonneg (f' := fun y => 1 - Real.cos y)
    · intro y
      exact (hasDerivAt_id' y).sub (Real.hasDerivAt_sin y)
    · intro y
      exact sub_nonneg.mpr (Real.cos_le_one y)
  suffices hbound : ∀ x, |x-E| ≤ |keplerMean e x - M|/(1-e) by
    refine ⟨hbound, ?_⟩
    intro x r δ hu
    apply le_trans (hbound x)
    apply div_le_div_of_nonneg_right _ (sub_nonneg.mpr h1.le)
    have ht := abs_add r ((keplerMean e x - M) - r)
    rw [show r + ((keplerMean e x - M) - r) = keplerMean e x - M by ring] at ht
    exact ht.trans (add_le_add_left hu _)
  intro x
  apply (le_div_iff (sub_pos.mpr h1)).mpr
  rw [← he]
  rcases le_total E x with h | h
  · rw [abs_of_nonneg (sub_nonneg.mpr h), abs_of_nonneg (sub_nonneg.mpr (mono.monotone h))]
    unfold keplerMean
    have g := mul_le_mul_of_nonneg_left (slow h) h0
    dsimp only at g
    linarith only [g]
  · rw [abs_of_nonpos (sub_nonpos.mpr h), abs_of_nonpos (sub_nonpos.mpr (mono.monotone h))]
    unfold keplerMean
    have g := mul_le_mul_of_nonneg_left (slow h) h0
    dsimp only at g
    linarith only [g]

-- formula orbit.twobody.mean
-- scope The true-to-eccentric anomaly direction is a unit vector after positive radial scaling and the cancellation-resistant mean anomaly identity holds.
-- open Floating-point half-angle reduction, atan2 branch cuts, series truncation and time advancement.
theorem epoch_anomaly (e c s b E : ℝ) (h : c^2+s^2=1) (hb : b^2=1-e^2)
    (hp : 0 < 1+e*c) :
    ((e+c)/(1+e*c))^2 + (b*s/(1+e*c))^2 = 1 ∧
    keplerMean e E = (1-e)*E + e*(E-Real.sin E) := by
  constructor
  · field_simp
    rw [mul_pow, hb]
    linear_combination (1-e^2) * h
  · unfold keplerMean
    ring

-- formula orbit.twobody.elements
-- scope In perifocal axes the scaled Cartesian state has the expected radius, angular momentum and vis-viva energy for a bound orbit.
-- open Executable arithmetic, model selection, gravity data, elliptic solve and composition with the reference frame.
theorem elliptic_state (a e c s b k μ : ℝ) (h : c^2+s^2=1) (hb : b^2=1-e^2)
    (hk : k^2=μ*a) (hd : a*(1-e*c) ≠ 0) :
    let x := a*(c-e)
    let y := a*b*s
    let r := a*(1-e*c)
    let vx := -k*s/r
    let vy := k*b*c/r
    x^2+y^2=r^2 ∧ x*vy-y*vx=k*b ∧ r^2*(vx^2+vy^2)=μ*a*(1-(e*c)^2) := by
  dsimp
  refine ⟨?_,?_,?_⟩
  · rw [mul_pow (a*b), mul_pow a b, hb]
    linear_combination a^2*(1-e^2) * h
  · field_simp
    linear_combination a*k*b * h
  · rw [div_pow, div_pow, ← add_div, mul_div_cancel₀ _ (pow_ne_zero 2 hd)]
    rw [mul_pow, mul_pow (k*b), mul_pow k b, neg_sq, hk, hb]
    linear_combination μ*a * h

-- formula frames.rotation.perifocal
-- scope Active Z-X-Z rotations preserve squared vector norm at every step, hence also for the full perifocal rotation.
-- open Angle conventions at the caller, matrix composition order, frame provenance and rounding.
theorem perifocal_norm (x y z Ω i ω : ℝ) :
    let x₁ := x*Real.cos ω - y*Real.sin ω
    let y₁ := x*Real.sin ω + y*Real.cos ω
    let y₂ := y₁*Real.cos i - z*Real.sin i
    let z₂ := y₁*Real.sin i + z*Real.cos i
    (x₁*Real.cos Ω - y₂*Real.sin Ω)^2 + (x₁*Real.sin Ω + y₂*Real.cos Ω)^2 + z₂^2 =
      x^2+y^2+z^2 := by
  have rot (u v t : ℝ) :
      (u*Real.cos t - v*Real.sin t)^2 + (u*Real.sin t + v*Real.cos t)^2 = u^2+v^2 := by
    linear_combination (u^2+v^2) * Real.sin_sq_add_cos_sq t
  dsimp
  rw [rot, add_assoc, rot, ← add_assoc, rot]

-- formula orbit.j2.secular
-- scope The perigee rate cancels at the critical inclination and the node rate reverses with the inclination cosine.
-- open Derivation from the disturbing potential, fitted constants and domain of secular validity.
theorem j2_inclination (k c : ℝ) (h : 5*c^2=1) :
    k/2*(5*c*c-1)=0 ∧ -k*(-c) = -(-k*c) := by
  constructor
  · linear_combination k/2 * h
  · ring

-- formula orbit.forces.j2j4
-- scope Removing the latitude division gives the same vertical zonal term off the equator and a finite value on it.
-- open Full gradient of each zonal potential, normalization and numerical agreement with a gravity reference.
theorem zonal_vertical (u n p d : ℝ) :
    (u≠0 → u*(n*p - (1-u^2)/u*d) = u*n*p - (1-u^2)*d) ∧
    (u=0 → u*n*p - (1-u^2)*d = -d) := by
  constructor
  · intro h
    field_simp
    ring
  · intro h
    simp [h]

-- formula orbit.sgp4.initl
-- scope The elliptic eccentricity bound gives a positive beta cubed denominator for a positive initial axis.
-- open SGP4 model, mean motion recovery, other denominators, validity of TLE inputs and propagation error.
theorem init_denominator (e a : ℝ) (h : 0 ≤ e) (he : e<1) (ha : 0<a) :
    0 < a^2 * (Real.sqrt (1-e^2))^3 := by
  have hp : 0 < 1-e^2 := by nlinarith
  exact mul_pos (pow_pos ha _) (pow_pos (Real.sqrt_pos.mpr hp) _)

-- formula stats.covariance.psd
-- scope Exact equivalence of a positively scaled real block quadratic form with the positive or zero pivot tests, including singular blocks.
-- open IEEE binary64 decoding, array and integer implementation, recursive composition and the statistical validity of the reported uncertainty.
theorem covariance_pivot {V : Type} [Zero V] (p scale : ℝ) (hs : 0 < scale)
    (b q : V → ℝ) (hb : b 0 = 0) (hq : q 0 = 0) :
    (∀ (x : ℝ) (y : V), 0 ≤ scale * (p*x^2 + 2*b y*x + q y)) ↔
      (p = 0 ∧ (∀ y, b y = 0) ∧ ∀ y, 0 ≤ q y) ∨
      (0 < p ∧ ∀ y, 0 ≤ p*q y - (b y)^2) := by
  simp only [mul_nonneg_iff_of_pos_left hs]
  have splitQ (x : ℝ) (y : V) :
      p * (p*x^2 + 2*b y*x + q y) = (p*x + b y)^2 + (p*q y - (b y)^2) := by ring
  constructor
  · intro h
    have hp : 0 ≤ p := by simpa [hb, hq] using h 1 0
    rcases hp.eq_or_lt with hz | hp'
    · left
      subst p
      refine ⟨rfl, ?_, fun y => by simpa using h 0 y⟩
      intro y
      by_contra hn
      have bad := h (-(q y + 1)/(2*b y)) y
      have e : 2*b y * (-(q y + 1)/(2*b y)) = -(q y + 1) := by
        field_simp
        ring
      simp only [zero_mul, zero_add, e] at bad
      linarith
    · right
      refine ⟨hp', ?_⟩
      intro y
      have witness := mul_nonneg hp (h (-b y / p) y)
      have e : p * (-b y / p) + b y = 0 := by
        rw [mul_div_cancel₀ _ hp'.ne']
        ring
      rw [splitQ, e] at witness
      simpa using witness
  · rintro (⟨hz, hzero, hq'⟩ | ⟨hp, hres⟩) x y
    · simpa [hz, hzero] using hq' y
    · apply nonneg_of_mul_nonneg_right _ hp
      rw [splitQ]
      exact add_nonneg (sq_nonneg _) (hres y)

-- formula stats.mean.sample
-- scope For a nonempty list the real arithmetic mean uniquely solves the zero residual sum equation.
-- open Floating-point summation, overflow and the behavior on invalid samples.
theorem mean_unique (xs : List ℝ) (h : 0 < xs.length) (m : ℝ) :
    xs.sum - (xs.length : ℝ)*m=0 ↔ m=xs.sum/(xs.length : ℝ) := by
  have hn : (xs.length : ℝ) ≠ 0 := by exact_mod_cast h.ne'
  rw [eq_div_iff hn, sub_eq_zero, mul_comm, eq_comm]

-- formula time.scale.tai
-- scope UTC and TAI arithmetic are inverse given a fixed external offset.
-- open Leap labels, the selected table, time span limits and exact integer representation.
theorem tai_inverse (u d : ℝ) : (u+d)-d = u ∧ (u-d)+d=u := by constructor <;> ring

-- formula time.scale.tt
-- scope The exact TT offset in seconds is reversible and preserves time intervals.
-- open Rounding at the Rust boundary, astronomical conventions and timestamp range.
theorem tt_offset (a b : ℝ) : (a+32.184)-32.184=a ∧ (a+32.184)-(b+32.184)=a-b := by constructor <;> ring

-- formula num.interp.window
-- scope A bounded window contains its anchor and stays in range. For equal rounded distances, comparing exact residuals preserves nearest-node ordering and ties.
-- open Binary64 residual extraction, epoch search, tie policy and the separate OEM integer-time implementation.
theorem centred_nodes (n k i : ℕ) (hk : 0 < k) (hkn : k ≤ n) (hi : i < n)
    (d left right : ℝ) :
    let s := min (i - k/2) (n-k)
    s ≤ i ∧ i < s+k ∧ s+k ≤ n ∧
    (d+right < d+left ↔ right < left) ∧ (d+left = d+right ↔ left = right) := by
  dsimp
  refine ⟨?_,?_,?_,add_lt_add_iff_left d,add_right_inj d⟩ <;> omega

-- formula num.interp.cubic
-- scope With interval length h, the two-point Hermite basis exactly reproduces any cubic polynomial at fraction t.
-- open Floating-point node scaling, divided differences and correspondence to the derivative evaluator.
theorem cubic_reproduction (a b c d h t : ℝ) :
    (2*t^3-3*t^2+1)*a + (t^3-2*t^2+t)*h*b +
    (-2*t^3+3*t^2)*(a+b*h+c*h^2+d*h^3) +
    (t^3-t^2)*h*(b+2*c*h+3*d*h^2) = a+b*(h*t)+c*(h*t)^2+d*(h*t)^3 := by
  ring

-- formula time.scale.utc
-- scope A given offset selects the unique UTC scalar on the corresponding affine time segment.
-- open Choice of segment, leap labels, inverse ambiguity and binary64 range and rounding.
theorem utc_segment (t d u : ℝ) : u+d=t ↔ u=t-d := by
  constructor <;> intro h <;> linarith

-- formula time.scale.taiFromTt
-- scope Inverse TT offset recovers the unique TAI coordinate on the same scale origin.
-- open Floating-point subtraction and timestamp range.
theorem inverse_tt (t a : ℝ) : a + 32.184 = t ↔ a = t - 32.184 := by
  constructor <;> intro h <;> linarith

-- formula time.julian.date
-- scope On an equal-length calendar day the Gregorian ordinal plus its fraction maps to a Julian day between consecutive midnight boundaries.
-- open Chrono date validation, ordinal conversion, time scale selection and floating-point rounding near midnight.
theorem jd_midnight (ordinal f : ℝ) (h : 0 ≤ f) (h' : f < 1) :
    ordinal + 1721424.5 ≤ ordinal + 1721424.5 + f ∧
    ordinal + 1721424.5 + f < ordinal + 1 + 1721424.5 := by
  constructor <;> linarith

-- formula time.julian.calendar
-- scope Removing the offset and taking the floor recovers the exact ordinal and fraction, including negative ordinals.
-- open Gregorian ordinal mapping in Chrono, represented range and floating-point division of the calendar day.
theorem jd_ordinal (d : ℤ) (f : ℝ) (h : 0 ≤ f) (h' : f < 1) :
    let jd := (d:ℝ) + 1721424.5 + f
    ⌊jd - 1721424.5⌋ = d ∧ jd - ((d:ℝ)+1721424.5) = f := by
  dsimp
  constructor
  · apply Int.floor_eq_iff.mpr
    constructor <;> linarith
  · ring

-- formula time.julian.mjd
-- scope The modified Julian date offset preserves date differences and is reversible.
-- open Gregorian calendar conversion, leap years, time scale choice and floating-point precision.
theorem mjd_offset (a b : ℝ) :
    a-2400000.5+2400000.5=a ∧ (a-2400000.5)-(b-2400000.5)=a-b := by constructor <;> ring

-- formula time.leap.taiMinusUtc
-- scope In a strictly increasing sequence of effective times each valid interval selects a unique entry.
-- open Table provenance, boundary parser, actual lookup implementation and post-table policy.
theorem leap_unique (t : ℕ → ℝ) (h : StrictMono t) (x : ℝ) (i j : ℕ)
    (hi : t i ≤ x ∧ x < t (i+1)) (hj : t j ≤ x ∧ x < t (j+1)) : i=j := by
  rcases lt_trichotomy i j with hij|hij|hij
  · exact False.elim ((not_le.mpr hi.2) ((h.monotone (Nat.succ_le_of_lt hij)).trans hj.1))
  · exact hij
  · exact False.elim ((not_le.mpr hj.2) ((h.monotone (Nat.succ_le_of_lt hij)).trans hi.1))

end Stkcraft
