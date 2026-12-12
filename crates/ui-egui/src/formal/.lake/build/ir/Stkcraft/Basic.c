// Lean compiler output
// Module: Stkcraft.Basic
// Imports: Init Mathlib
#include <lean/lean.h>
#if defined(__clang__)
#pragma clang diagnostic ignored "-Wunused-parameter"
#pragma clang diagnostic ignored "-Wunused-label"
#elif defined(__GNUC__) && !defined(__CLANG__)
#pragma GCC diagnostic ignored "-Wunused-parameter"
#pragma GCC diagnostic ignored "-Wunused-label"
#pragma GCC diagnostic ignored "-Wunused-but-set-variable"
#endif
#ifdef __cplusplus
extern "C" {
#endif
extern lean_object* l___private_Mathlib_Data_Real_Basic_0__Real_zero;
static lean_object* l_Stkcraft_Quat_one___closed__1;
LEAN_EXPORT lean_object* l_Stkcraft_instMulQuat;
static lean_object* l_Stkcraft_instMulQuat___closed__1;
LEAN_EXPORT lean_object* l_Stkcraft_instOneQuat;
extern lean_object* l___private_Mathlib_Data_Real_Basic_0__Real_one;
lean_object* l_Real_definition____x40_Mathlib_Data_Real_Basic___hyg_1021_(lean_object*, lean_object*);
LEAN_EXPORT lean_object* l_Stkcraft_Quat_one;
lean_object* l_Real_definition____x40_Mathlib_Data_Real_Basic___hyg_691_(lean_object*, lean_object*);
LEAN_EXPORT lean_object* l_Stkcraft_Quat_mul(lean_object*, lean_object*);
lean_object* l_Real_definition____x40_Mathlib_Data_Real_Basic___hyg_868_(lean_object*);
LEAN_EXPORT lean_object* l_Stkcraft_Quat_mul(lean_object* x_1, lean_object* x_2) {
_start:
{
lean_object* x_3; lean_object* x_4; lean_object* x_5; lean_object* x_6; lean_object* x_7; lean_object* x_8; lean_object* x_9; lean_object* x_10; lean_object* x_11; lean_object* x_12; lean_object* x_13; lean_object* x_14; lean_object* x_15; lean_object* x_16; lean_object* x_17; lean_object* x_18; lean_object* x_19; lean_object* x_20; lean_object* x_21; lean_object* x_22; lean_object* x_23; lean_object* x_24; lean_object* x_25; lean_object* x_26; lean_object* x_27; lean_object* x_28; lean_object* x_29; lean_object* x_30; lean_object* x_31; lean_object* x_32; lean_object* x_33; lean_object* x_34; lean_object* x_35; lean_object* x_36; lean_object* x_37; lean_object* x_38; lean_object* x_39; lean_object* x_40; lean_object* x_41; lean_object* x_42; lean_object* x_43; lean_object* x_44; lean_object* x_45; 
x_3 = lean_ctor_get(x_1, 0);
lean_inc(x_3);
x_4 = lean_ctor_get(x_2, 0);
lean_inc(x_4);
lean_inc(x_4);
lean_inc(x_3);
x_5 = l_Real_definition____x40_Mathlib_Data_Real_Basic___hyg_1021_(x_3, x_4);
x_6 = lean_ctor_get(x_1, 1);
lean_inc(x_6);
x_7 = lean_ctor_get(x_2, 1);
lean_inc(x_7);
lean_inc(x_7);
lean_inc(x_6);
x_8 = l_Real_definition____x40_Mathlib_Data_Real_Basic___hyg_1021_(x_6, x_7);
x_9 = l_Real_definition____x40_Mathlib_Data_Real_Basic___hyg_868_(x_8);
x_10 = l_Real_definition____x40_Mathlib_Data_Real_Basic___hyg_691_(x_5, x_9);
x_11 = lean_ctor_get(x_1, 2);
lean_inc(x_11);
x_12 = lean_ctor_get(x_2, 2);
lean_inc(x_12);
lean_inc(x_12);
lean_inc(x_11);
x_13 = l_Real_definition____x40_Mathlib_Data_Real_Basic___hyg_1021_(x_11, x_12);
x_14 = l_Real_definition____x40_Mathlib_Data_Real_Basic___hyg_868_(x_13);
x_15 = l_Real_definition____x40_Mathlib_Data_Real_Basic___hyg_691_(x_10, x_14);
x_16 = lean_ctor_get(x_1, 3);
lean_inc(x_16);
lean_dec(x_1);
x_17 = lean_ctor_get(x_2, 3);
lean_inc(x_17);
lean_dec(x_2);
lean_inc(x_17);
lean_inc(x_16);
x_18 = l_Real_definition____x40_Mathlib_Data_Real_Basic___hyg_1021_(x_16, x_17);
x_19 = l_Real_definition____x40_Mathlib_Data_Real_Basic___hyg_868_(x_18);
x_20 = l_Real_definition____x40_Mathlib_Data_Real_Basic___hyg_691_(x_15, x_19);
lean_inc(x_7);
lean_inc(x_3);
x_21 = l_Real_definition____x40_Mathlib_Data_Real_Basic___hyg_1021_(x_3, x_7);
lean_inc(x_4);
lean_inc(x_6);
x_22 = l_Real_definition____x40_Mathlib_Data_Real_Basic___hyg_1021_(x_6, x_4);
x_23 = l_Real_definition____x40_Mathlib_Data_Real_Basic___hyg_691_(x_21, x_22);
lean_inc(x_17);
lean_inc(x_11);
x_24 = l_Real_definition____x40_Mathlib_Data_Real_Basic___hyg_1021_(x_11, x_17);
x_25 = l_Real_definition____x40_Mathlib_Data_Real_Basic___hyg_691_(x_23, x_24);
lean_inc(x_12);
lean_inc(x_16);
x_26 = l_Real_definition____x40_Mathlib_Data_Real_Basic___hyg_1021_(x_16, x_12);
x_27 = l_Real_definition____x40_Mathlib_Data_Real_Basic___hyg_868_(x_26);
x_28 = l_Real_definition____x40_Mathlib_Data_Real_Basic___hyg_691_(x_25, x_27);
lean_inc(x_12);
lean_inc(x_3);
x_29 = l_Real_definition____x40_Mathlib_Data_Real_Basic___hyg_1021_(x_3, x_12);
lean_inc(x_17);
lean_inc(x_6);
x_30 = l_Real_definition____x40_Mathlib_Data_Real_Basic___hyg_1021_(x_6, x_17);
x_31 = l_Real_definition____x40_Mathlib_Data_Real_Basic___hyg_868_(x_30);
x_32 = l_Real_definition____x40_Mathlib_Data_Real_Basic___hyg_691_(x_29, x_31);
lean_inc(x_4);
lean_inc(x_11);
x_33 = l_Real_definition____x40_Mathlib_Data_Real_Basic___hyg_1021_(x_11, x_4);
x_34 = l_Real_definition____x40_Mathlib_Data_Real_Basic___hyg_691_(x_32, x_33);
lean_inc(x_7);
lean_inc(x_16);
x_35 = l_Real_definition____x40_Mathlib_Data_Real_Basic___hyg_1021_(x_16, x_7);
x_36 = l_Real_definition____x40_Mathlib_Data_Real_Basic___hyg_691_(x_34, x_35);
x_37 = l_Real_definition____x40_Mathlib_Data_Real_Basic___hyg_1021_(x_3, x_17);
x_38 = l_Real_definition____x40_Mathlib_Data_Real_Basic___hyg_1021_(x_6, x_12);
x_39 = l_Real_definition____x40_Mathlib_Data_Real_Basic___hyg_691_(x_37, x_38);
x_40 = l_Real_definition____x40_Mathlib_Data_Real_Basic___hyg_1021_(x_11, x_7);
x_41 = l_Real_definition____x40_Mathlib_Data_Real_Basic___hyg_868_(x_40);
x_42 = l_Real_definition____x40_Mathlib_Data_Real_Basic___hyg_691_(x_39, x_41);
x_43 = l_Real_definition____x40_Mathlib_Data_Real_Basic___hyg_1021_(x_16, x_4);
x_44 = l_Real_definition____x40_Mathlib_Data_Real_Basic___hyg_691_(x_42, x_43);
x_45 = lean_alloc_ctor(0, 4, 0);
lean_ctor_set(x_45, 0, x_20);
lean_ctor_set(x_45, 1, x_28);
lean_ctor_set(x_45, 2, x_36);
lean_ctor_set(x_45, 3, x_44);
return x_45;
}
}
static lean_object* _init_l_Stkcraft_instMulQuat___closed__1() {
_start:
{
lean_object* x_1; 
x_1 = lean_alloc_closure((void*)(l_Stkcraft_Quat_mul), 2, 0);
return x_1;
}
}
static lean_object* _init_l_Stkcraft_instMulQuat() {
_start:
{
lean_object* x_1; 
x_1 = l_Stkcraft_instMulQuat___closed__1;
return x_1;
}
}
static lean_object* _init_l_Stkcraft_Quat_one___closed__1() {
_start:
{
lean_object* x_1; lean_object* x_2; lean_object* x_3; 
x_1 = l___private_Mathlib_Data_Real_Basic_0__Real_one;
x_2 = l___private_Mathlib_Data_Real_Basic_0__Real_zero;
x_3 = lean_alloc_ctor(0, 4, 0);
lean_ctor_set(x_3, 0, x_1);
lean_ctor_set(x_3, 1, x_2);
lean_ctor_set(x_3, 2, x_2);
lean_ctor_set(x_3, 3, x_2);
return x_3;
}
}
static lean_object* _init_l_Stkcraft_Quat_one() {
_start:
{
lean_object* x_1; 
x_1 = l_Stkcraft_Quat_one___closed__1;
return x_1;
}
}
static lean_object* _init_l_Stkcraft_instOneQuat() {
_start:
{
lean_object* x_1; 
x_1 = l_Stkcraft_Quat_one;
return x_1;
}
}
lean_object* initialize_Init(uint8_t builtin, lean_object*);
lean_object* initialize_Mathlib(uint8_t builtin, lean_object*);
static bool _G_initialized = false;
LEAN_EXPORT lean_object* initialize_Stkcraft_Basic(uint8_t builtin, lean_object* w) {
lean_object * res;
if (_G_initialized) return lean_io_result_mk_ok(lean_box(0));
_G_initialized = true;
res = initialize_Init(builtin, lean_io_mk_world());
if (lean_io_result_is_error(res)) return res;
lean_dec_ref(res);
res = initialize_Mathlib(builtin, lean_io_mk_world());
if (lean_io_result_is_error(res)) return res;
lean_dec_ref(res);
l_Stkcraft_instMulQuat___closed__1 = _init_l_Stkcraft_instMulQuat___closed__1();
lean_mark_persistent(l_Stkcraft_instMulQuat___closed__1);
l_Stkcraft_instMulQuat = _init_l_Stkcraft_instMulQuat();
lean_mark_persistent(l_Stkcraft_instMulQuat);
l_Stkcraft_Quat_one___closed__1 = _init_l_Stkcraft_Quat_one___closed__1();
lean_mark_persistent(l_Stkcraft_Quat_one___closed__1);
l_Stkcraft_Quat_one = _init_l_Stkcraft_Quat_one();
lean_mark_persistent(l_Stkcraft_Quat_one);
l_Stkcraft_instOneQuat = _init_l_Stkcraft_instOneQuat();
lean_mark_persistent(l_Stkcraft_instOneQuat);
return lean_io_result_mk_ok(lean_box(0));
}
#ifdef __cplusplus
}
#endif
