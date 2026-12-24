#![allow(dead_code)]
//! Runtime theme system for Synapsis.
//!
//! Five designs (Synapse, GHub, Adrenalin, Nvidia, RedDragon) each have a dark and a light
//! palette. The active palette is held in a thread-local cell and read through the colour and
//! layout functions below, so every page follows a theme change at once without a restart.
//! Light zone shapes stay rounded squares in every theme (see paint_mesh in widgets.rs).

use std::cell::Cell;

use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Margin, RichText, Stroke, TextStyle, Visuals,
};
use crate::core::state::{ThemeColor, ThemeDesign};

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub light: bool,
    pub name: &'static str,
    pub bg: Color32,
    pub sidebar: Color32,
    pub topbar: Color32,
    pub header: Color32,
    pub surface: Color32,
    pub surface_2: Color32,
    pub surface_3: Color32,
    pub border: Color32,
    pub border_soft: Color32,
    pub accent: Color32,
    pub accent_dim: Color32,
    pub accent_hover: Color32,
    pub on_accent: Color32,
    pub cyan: Color32,
    pub magenta: Color32,
    pub amber: Color32,
    pub red: Color32,
    pub purple: Color32,
    pub text: Color32,
    pub text_dim: Color32,
    pub muted: Color32,
    pub tab_text: Color32,
    pub sidebar_selected: Color32,
    pub sidebar_hover: Color32,
    pub tab_selected_fill: Color32,
    pub tab_selected_text: Color32,
    pub tab_underline: f32,
    pub tab_radius: u8,
    pub header_title: Color32,
    pub icon: Color32,
    pub icon_dim: Color32,
    pub avatar: Color32,
    pub input_bg: Color32,
    pub selection_bg: Color32,
    pub track: Color32,
    pub knob: Color32,
    pub toggle_off: Color32,
    pub value_border: Color32,
    pub mesh_backplate: Color32,
    pub mesh_dim: [u8; 3],
    pub mesh_dim_stroke: Color32,
    pub strip_bg: Color32,
    pub toast_bg: Color32,
    pub overlay: Color32,
    pub card_selected: Color32,
    pub soft_fill: Color32,
    pub card_stroke: Color32,
    pub danger_fill: Color32,
    pub danger_stroke: Color32,
    pub danger_text: Color32,
    // Shape and layout choices for the design.
    pub appbar_h: f32,
    pub header_h: f32,
    pub sidebar_w: f32,
    pub content_max: f32,
    pub content_margin_x: f32,
    pub content_margin_y: f32,
    pub card_radius: u8,
    pub card_margin: i8,
    pub soft_radius: u8,
    pub button_radius: u8,
    pub pill_radius: u8,
    pub badge_radius: u8,
    pub nav_row_round: u8,
    pub nav_bar_w: f32,
    pub item_spacing: f32,
    pub button_pad_x: f32,
    pub button_pad_y: f32,
    pub interact_h: f32,
    pub card_gap_px: f32,
    pub small_caps: bool,
}

const fn c(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

fn palette_for(design: ThemeDesign, light: bool) -> Palette {
    match (design, light) {
        (ThemeDesign::Synapse, false) => Palette {
            light: false,
            name: "Synapse",
            bg: c(28, 28, 28),
            sidebar: c(21, 21, 21),
            topbar: c(5, 5, 5),
            header: c(28, 28, 28),
            surface: c(16, 16, 16),
            surface_2: c(36, 36, 36),
            surface_3: c(42, 42, 42),
            border: c(38, 38, 38),
            border_soft: c(30, 30, 30),
            accent: c(68, 214, 44),
            accent_dim: c(30, 58, 24),
            accent_hover: c(110, 255, 85),
            on_accent: c(8, 18, 10),
            cyan: c(0, 168, 255),
            magenta: c(255, 86, 196),
            amber: c(255, 184, 77),
            red: c(255, 92, 108),
            purple: c(162, 104, 255),
            text: c(242, 242, 242),
            text_dim: c(184, 184, 184),
            muted: c(154, 154, 154),
            tab_text: c(175, 175, 175),
            sidebar_selected: c(30, 42, 27),
            sidebar_hover: c(225, 225, 225),
            tab_selected_fill: Color32::TRANSPARENT,
            tab_selected_text: c(68, 214, 44),
            tab_underline: 2.0,
            tab_radius: 4,
            header_title: c(205, 205, 205),
            icon: c(190, 190, 190),
            icon_dim: c(85, 85, 85),
            avatar: c(255, 122, 0),
            input_bg: c(18, 18, 18),
            selection_bg: c(42, 86, 32),
            track: c(70, 70, 70),
            knob: c(245, 245, 245),
            toggle_off: c(74, 74, 74),
            value_border: c(60, 120, 48),
            mesh_backplate: c(9, 13, 21),
            mesh_dim: [16, 22, 32],
            mesh_dim_stroke: c(34, 46, 64),
            strip_bg: c(10, 14, 22),
            toast_bg: c(18, 27, 41),
            overlay: Color32::from_rgba_unmultiplied(2, 4, 8, 205),
            card_selected: c(30, 42, 27),
            soft_fill: c(20, 20, 20),
            card_stroke: c(32, 32, 32),
            danger_fill: c(74, 26, 34),
            danger_stroke: c(150, 52, 66),
            danger_text: c(255, 220, 224),
            appbar_h: 34.0,
            header_h: 42.0,
            sidebar_w: 230.0,
            content_max: 1220.0,
            content_margin_x: 20.0,
            content_margin_y: 14.0,
            card_radius: 6,
            card_margin: 20,
            soft_radius: 5,
            button_radius: 4,
            pill_radius: 15,
            badge_radius: 5,
            nav_row_round: 3,
            nav_bar_w: 2.0,
            item_spacing: 9.0,
            button_pad_x: 13.0,
            button_pad_y: 7.0,
            interact_h: 32.0,
            card_gap_px: 14.0,
            small_caps: false,
        },
        (ThemeDesign::Synapse, true) => Palette {
            light: true,
            name: "Synapse Light",
            bg: c(242, 245, 240),
            sidebar: c(231, 236, 229),
            topbar: c(255, 255, 255),
            header: c(248, 250, 246),
            surface: c(255, 255, 255),
            surface_2: c(237, 241, 235),
            surface_3: c(225, 232, 222),
            border: c(205, 214, 201),
            border_soft: c(222, 228, 219),
            accent: c(43, 145, 39),
            accent_dim: c(214, 236, 209),
            accent_hover: c(57, 170, 48),
            on_accent: c(255, 255, 255),
            cyan: c(0, 110, 178),
            magenta: c(170, 38, 120),
            amber: c(166, 98, 0),
            red: c(196, 40, 54),
            purple: c(102, 62, 176),
            text: c(27, 31, 27),
            text_dim: c(58, 66, 58),
            muted: c(95, 104, 95),
            tab_text: c(77, 87, 77),
            sidebar_selected: c(214, 235, 208),
            sidebar_hover: c(38, 46, 38),
            tab_selected_fill: Color32::TRANSPARENT,
            tab_selected_text: c(43, 145, 39),
            tab_underline: 2.0,
            tab_radius: 4,
            header_title: c(48, 56, 48),
            icon: c(66, 76, 66),
            icon_dim: c(150, 158, 150),
            avatar: c(232, 108, 0),
            input_bg: c(245, 248, 244),
            selection_bg: c(205, 232, 199),
            track: c(196, 204, 192),
            knob: c(255, 255, 255),
            toggle_off: c(168, 176, 164),
            value_border: c(120, 178, 112),
            mesh_backplate: c(226, 232, 224),
            mesh_dim: [214, 220, 212],
            mesh_dim_stroke: c(176, 186, 176),
            strip_bg: c(228, 234, 226),
            toast_bg: c(255, 255, 255),
            overlay: Color32::from_rgba_unmultiplied(20, 28, 20, 120),
            card_selected: c(214, 235, 208),
            soft_fill: c(246, 249, 244),
            card_stroke: c(214, 222, 210),
            danger_fill: c(253, 232, 234),
            danger_stroke: c(196, 60, 74),
            danger_text: c(140, 24, 34),
            appbar_h: 34.0,
            header_h: 42.0,
            sidebar_w: 230.0,
            content_max: 1220.0,
            content_margin_x: 20.0,
            content_margin_y: 14.0,
            card_radius: 6,
            card_margin: 20,
            soft_radius: 5,
            button_radius: 4,
            pill_radius: 15,
            badge_radius: 5,
            nav_row_round: 3,
            nav_bar_w: 2.0,
            item_spacing: 9.0,
            button_pad_x: 13.0,
            button_pad_y: 7.0,
            interact_h: 32.0,
            card_gap_px: 14.0,
            small_caps: false,
        },
        (ThemeDesign::GHub, false) => Palette {
            light: false,
            name: "GHub",
            bg: c(23, 26, 32),
            sidebar: c(17, 19, 24),
            topbar: c(12, 14, 18),
            header: c(27, 31, 39),
            surface: c(31, 35, 44),
            surface_2: c(43, 49, 61),
            surface_3: c(53, 60, 75),
            border: c(52, 59, 73),
            border_soft: c(40, 46, 57),
            accent: c(0, 176, 255),
            accent_dim: c(13, 51, 71),
            accent_hover: c(92, 210, 255),
            on_accent: c(4, 18, 28),
            cyan: c(56, 198, 255),
            magenta: c(255, 106, 213),
            amber: c(245, 185, 66),
            red: c(255, 93, 108),
            purple: c(167, 139, 250),
            text: c(240, 243, 247),
            text_dim: c(195, 203, 216),
            muted: c(141, 152, 170),
            tab_text: c(160, 170, 187),
            sidebar_selected: c(23, 52, 74),
            sidebar_hover: c(235, 245, 255),
            tab_selected_fill: c(0, 176, 255),
            tab_selected_text: c(5, 20, 30),
            tab_underline: 0.0,
            tab_radius: 15,
            header_title: c(225, 232, 242),
            icon: c(204, 214, 228),
            icon_dim: c(104, 114, 131),
            avatar: c(0, 176, 255),
            input_bg: c(18, 21, 27),
            selection_bg: c(19, 66, 93),
            track: c(68, 77, 94),
            knob: c(245, 249, 255),
            toggle_off: c(76, 86, 104),
            value_border: c(0, 135, 196),
            mesh_backplate: c(15, 18, 24),
            mesh_dim: [28, 35, 47],
            mesh_dim_stroke: c(58, 70, 90),
            strip_bg: c(17, 21, 28),
            toast_bg: c(27, 34, 45),
            overlay: Color32::from_rgba_unmultiplied(3, 6, 11, 195),
            card_selected: c(20, 50, 71),
            soft_fill: c(26, 30, 38),
            card_stroke: c(46, 53, 66),
            danger_fill: c(72, 30, 39),
            danger_stroke: c(178, 70, 88),
            danger_text: c(255, 226, 230),
            appbar_h: 40.0,
            header_h: 36.0,
            sidebar_w: 238.0,
            content_max: 1260.0,
            content_margin_x: 24.0,
            content_margin_y: 18.0,
            card_radius: 10,
            card_margin: 18,
            soft_radius: 8,
            button_radius: 16,
            pill_radius: 16,
            badge_radius: 8,
            nav_row_round: 7,
            nav_bar_w: 0.0,
            item_spacing: 10.0,
            button_pad_x: 15.0,
            button_pad_y: 8.0,
            interact_h: 34.0,
            card_gap_px: 16.0,
            small_caps: false,
        },
        (ThemeDesign::GHub, true) => Palette {
            light: true,
            name: "GHub Light",
            bg: c(241, 244, 248),
            sidebar: c(229, 235, 243),
            topbar: c(255, 255, 255),
            header: c(247, 250, 253),
            surface: c(255, 255, 255),
            surface_2: c(233, 239, 246),
            surface_3: c(220, 230, 241),
            border: c(203, 214, 227),
            border_soft: c(220, 229, 239),
            accent: c(0, 119, 200),
            accent_dim: c(211, 233, 248),
            accent_hover: c(0, 98, 168),
            on_accent: c(255, 255, 255),
            cyan: c(0, 113, 175),
            magenta: c(172, 36, 145),
            amber: c(158, 96, 0),
            red: c(198, 40, 55),
            purple: c(100, 68, 190),
            text: c(20, 32, 46),
            text_dim: c(51, 71, 94),
            muted: c(92, 111, 133),
            tab_text: c(64, 84, 106),
            sidebar_selected: c(208, 231, 248),
            sidebar_hover: c(16, 34, 52),
            tab_selected_fill: c(0, 119, 200),
            tab_selected_text: c(255, 255, 255),
            tab_underline: 0.0,
            tab_radius: 15,
            header_title: c(32, 52, 74),
            icon: c(54, 76, 100),
            icon_dim: c(148, 164, 184),
            avatar: c(0, 119, 200),
            input_bg: c(245, 249, 253),
            selection_bg: c(205, 230, 248),
            track: c(192, 205, 220),
            knob: c(255, 255, 255),
            toggle_off: c(164, 178, 194),
            value_border: c(0, 119, 200),
            mesh_backplate: c(223, 231, 240),
            mesh_dim: [212, 220, 229],
            mesh_dim_stroke: c(170, 184, 200),
            strip_bg: c(226, 234, 243),
            toast_bg: c(255, 255, 255),
            overlay: Color32::from_rgba_unmultiplied(15, 25, 38, 115),
            card_selected: c(208, 231, 248),
            soft_fill: c(244, 248, 252),
            card_stroke: c(211, 222, 234),
            danger_fill: c(253, 231, 234),
            danger_stroke: c(198, 58, 76),
            danger_text: c(140, 22, 36),
            appbar_h: 40.0,
            header_h: 36.0,
            sidebar_w: 238.0,
            content_max: 1260.0,
            content_margin_x: 24.0,
            content_margin_y: 18.0,
            card_radius: 10,
            card_margin: 18,
            soft_radius: 8,
            button_radius: 16,
            pill_radius: 16,
            badge_radius: 8,
            nav_row_round: 7,
            nav_bar_w: 0.0,
            item_spacing: 10.0,
            button_pad_x: 15.0,
            button_pad_y: 8.0,
            interact_h: 34.0,
            card_gap_px: 16.0,
            small_caps: false,
        },
        (ThemeDesign::Adrenalin, false) => Palette {
            light: false,
            name: "Adrenalin",
            bg: c(19, 21, 25),
            sidebar: c(14, 16, 19),
            topbar: c(9, 10, 12),
            header: c(23, 25, 30),
            surface: c(26, 29, 35),
            surface_2: c(36, 40, 48),
            surface_3: c(44, 49, 59),
            border: c(48, 54, 64),
            border_soft: c(36, 41, 48),
            accent: c(255, 66, 56),
            accent_dim: c(74, 20, 20),
            accent_hover: c(255, 112, 102),
            on_accent: c(255, 255, 255),
            cyan: c(58, 168, 255),
            magenta: c(255, 100, 180),
            amber: c(255, 176, 32),
            red: c(255, 92, 92),
            purple: c(168, 120, 255),
            text: c(241, 242, 244),
            text_dim: c(194, 198, 206),
            muted: c(140, 146, 157),
            tab_text: c(164, 170, 180),
            sidebar_selected: c(58, 26, 26),
            sidebar_hover: c(255, 235, 232),
            tab_selected_fill: Color32::TRANSPARENT,
            tab_selected_text: c(255, 82, 72),
            tab_underline: 3.0,
            tab_radius: 2,
            header_title: c(218, 222, 228),
            icon: c(194, 198, 206),
            icon_dim: c(100, 105, 114),
            avatar: c(255, 66, 56),
            input_bg: c(15, 17, 21),
            selection_bg: c(80, 27, 27),
            track: c(62, 68, 78),
            knob: c(250, 250, 250),
            toggle_off: c(70, 76, 86),
            value_border: c(178, 56, 52),
            mesh_backplate: c(12, 14, 18),
            mesh_dim: [25, 29, 36],
            mesh_dim_stroke: c(54, 62, 74),
            strip_bg: c(14, 16, 20),
            toast_bg: c(28, 23, 24),
            overlay: Color32::from_rgba_unmultiplied(5, 5, 7, 200),
            card_selected: c(62, 26, 26),
            soft_fill: c(22, 25, 30),
            card_stroke: c(42, 47, 56),
            danger_fill: c(78, 24, 28),
            danger_stroke: c(186, 60, 64),
            danger_text: c(255, 226, 226),
            appbar_h: 32.0,
            header_h: 36.0,
            sidebar_w: 214.0,
            content_max: 1220.0,
            content_margin_x: 18.0,
            content_margin_y: 12.0,
            card_radius: 2,
            card_margin: 16,
            soft_radius: 2,
            button_radius: 2,
            pill_radius: 2,
            badge_radius: 2,
            nav_row_round: 1,
            nav_bar_w: 3.0,
            item_spacing: 7.0,
            button_pad_x: 12.0,
            button_pad_y: 6.0,
            interact_h: 30.0,
            card_gap_px: 12.0,
            small_caps: false,
        },
        (ThemeDesign::Adrenalin, true) => Palette {
            light: true,
            name: "Adrenalin Light",
            bg: c(244, 245, 247),
            sidebar: c(233, 235, 238),
            topbar: c(255, 255, 255),
            header: c(250, 250, 251),
            surface: c(255, 255, 255),
            surface_2: c(237, 239, 242),
            surface_3: c(224, 227, 232),
            border: c(201, 205, 212),
            border_soft: c(221, 224, 229),
            accent: c(200, 16, 46),
            accent_dim: c(247, 213, 216),
            accent_hover: c(166, 12, 38),
            on_accent: c(255, 255, 255),
            cyan: c(0, 110, 178),
            magenta: c(170, 38, 120),
            amber: c(158, 96, 0),
            red: c(196, 40, 54),
            purple: c(102, 62, 176),
            text: c(23, 25, 29),
            text_dim: c(59, 64, 72),
            muted: c(102, 108, 118),
            tab_text: c(82, 88, 98),
            sidebar_selected: c(243, 214, 217),
            sidebar_hover: c(38, 16, 18),
            tab_selected_fill: Color32::TRANSPARENT,
            tab_selected_text: c(200, 16, 46),
            tab_underline: 3.0,
            tab_radius: 2,
            header_title: c(48, 52, 60),
            icon: c(68, 74, 84),
            icon_dim: c(154, 160, 170),
            avatar: c(200, 16, 46),
            input_bg: c(247, 248, 250),
            selection_bg: c(247, 213, 216),
            track: c(196, 201, 209),
            knob: c(255, 255, 255),
            toggle_off: c(170, 176, 186),
            value_border: c(200, 16, 46),
            mesh_backplate: c(225, 228, 234),
            mesh_dim: [212, 216, 222],
            mesh_dim_stroke: c(170, 176, 186),
            strip_bg: c(228, 231, 236),
            toast_bg: c(255, 255, 255),
            overlay: Color32::from_rgba_unmultiplied(20, 16, 18, 115),
            card_selected: c(247, 213, 216),
            soft_fill: c(247, 248, 250),
            card_stroke: c(212, 216, 223),
            danger_fill: c(250, 228, 230),
            danger_stroke: c(196, 40, 54),
            danger_text: c(140, 16, 30),
            appbar_h: 32.0,
            header_h: 36.0,
            sidebar_w: 214.0,
            content_max: 1220.0,
            content_margin_x: 18.0,
            content_margin_y: 12.0,
            card_radius: 2,
            card_margin: 16,
            soft_radius: 2,
            button_radius: 2,
            pill_radius: 2,
            badge_radius: 2,
            nav_row_round: 1,
            nav_bar_w: 3.0,
            item_spacing: 7.0,
            button_pad_x: 12.0,
            button_pad_y: 6.0,
            interact_h: 30.0,
            card_gap_px: 12.0,
            small_caps: false,
        },
        (ThemeDesign::Nvidia, false) => Palette {
            light: false,
            name: "Nvidia",
            bg: c(17, 18, 17),
            sidebar: c(10, 11, 10),
            topbar: c(0, 0, 0),
            header: c(21, 22, 21),
            surface: c(26, 27, 26),
            surface_2: c(36, 37, 36),
            surface_3: c(45, 46, 45),
            border: c(47, 49, 47),
            border_soft: c(37, 39, 37),
            accent: c(118, 185, 0),
            accent_dim: c(38, 51, 0),
            accent_hover: c(150, 220, 24),
            on_accent: c(10, 15, 0),
            cyan: c(56, 178, 255),
            magenta: c(255, 100, 190),
            amber: c(230, 168, 0),
            red: c(229, 72, 77),
            purple: c(160, 120, 250),
            text: c(236, 236, 236),
            text_dim: c(185, 188, 182),
            muted: c(133, 138, 128),
            tab_text: c(156, 160, 152),
            sidebar_selected: c(38, 51, 0),
            sidebar_hover: c(238, 248, 224),
            tab_selected_fill: Color32::TRANSPARENT,
            tab_selected_text: c(118, 185, 0),
            tab_underline: 2.0,
            tab_radius: 0,
            header_title: c(206, 208, 202),
            icon: c(188, 190, 184),
            icon_dim: c(98, 100, 96),
            avatar: c(118, 185, 0),
            input_bg: c(13, 14, 13),
            selection_bg: c(44, 62, 0),
            track: c(58, 60, 56),
            knob: c(242, 244, 238),
            toggle_off: c(66, 68, 64),
            value_border: c(118, 185, 0),
            mesh_backplate: c(11, 12, 11),
            mesh_dim: [24, 26, 23],
            mesh_dim_stroke: c(54, 58, 51),
            strip_bg: c(12, 13, 12),
            toast_bg: c(24, 28, 19),
            overlay: Color32::from_rgba_unmultiplied(2, 3, 2, 205),
            card_selected: c(43, 57, 6),
            soft_fill: c(21, 22, 21),
            card_stroke: c(43, 45, 43),
            danger_fill: c(70, 24, 26),
            danger_stroke: c(160, 52, 56),
            danger_text: c(255, 226, 226),
            appbar_h: 28.0,
            header_h: 28.0,
            sidebar_w: 206.0,
            content_max: 1320.0,
            content_margin_x: 14.0,
            content_margin_y: 10.0,
            card_radius: 2,
            card_margin: 12,
            soft_radius: 1,
            button_radius: 1,
            pill_radius: 1,
            badge_radius: 1,
            nav_row_round: 0,
            nav_bar_w: 3.0,
            item_spacing: 5.0,
            button_pad_x: 10.0,
            button_pad_y: 4.0,
            interact_h: 28.0,
            card_gap_px: 9.0,
            small_caps: true,
        },
        (ThemeDesign::Nvidia, true) => Palette {
            light: true,
            name: "Nvidia Light",
            bg: c(245, 246, 245),
            sidebar: c(235, 237, 235),
            topbar: c(255, 255, 255),
            header: c(250, 251, 249),
            surface: c(255, 255, 255),
            surface_2: c(239, 241, 239),
            surface_3: c(227, 230, 227),
            border: c(201, 205, 199),
            border_soft: c(223, 226, 221),
            accent: c(79, 128, 0),
            accent_dim: c(227, 239, 204),
            accent_hover: c(61, 102, 0),
            on_accent: c(255, 255, 255),
            cyan: c(0, 110, 178),
            magenta: c(170, 38, 120),
            amber: c(158, 96, 0),
            red: c(196, 40, 54),
            purple: c(102, 62, 176),
            text: c(17, 19, 17),
            text_dim: c(53, 58, 53),
            muted: c(98, 106, 98),
            tab_text: c(78, 84, 78),
            sidebar_selected: c(230, 241, 209),
            sidebar_hover: c(30, 44, 0),
            tab_selected_fill: Color32::TRANSPARENT,
            tab_selected_text: c(79, 128, 0),
            tab_underline: 2.0,
            tab_radius: 0,
            header_title: c(44, 48, 44),
            icon: c(66, 72, 66),
            icon_dim: c(154, 160, 154),
            avatar: c(79, 128, 0),
            input_bg: c(248, 250, 247),
            selection_bg: c(227, 239, 204),
            track: c(194, 198, 192),
            knob: c(255, 255, 255),
            toggle_off: c(168, 174, 166),
            value_border: c(102, 150, 20),
            mesh_backplate: c(226, 230, 224),
            mesh_dim: [214, 218, 212],
            mesh_dim_stroke: c(172, 178, 170),
            strip_bg: c(229, 232, 227),
            toast_bg: c(255, 255, 255),
            overlay: Color32::from_rgba_unmultiplied(16, 20, 16, 115),
            card_selected: c(230, 241, 209),
            soft_fill: c(247, 249, 246),
            card_stroke: c(214, 218, 212),
            danger_fill: c(250, 228, 230),
            danger_stroke: c(196, 40, 54),
            danger_text: c(140, 16, 30),
            appbar_h: 28.0,
            header_h: 28.0,
            sidebar_w: 206.0,
            content_max: 1320.0,
            content_margin_x: 14.0,
            content_margin_y: 10.0,
            card_radius: 2,
            card_margin: 12,
            soft_radius: 1,
            button_radius: 1,
            pill_radius: 1,
            badge_radius: 1,
            nav_row_round: 0,
            nav_bar_w: 3.0,
            item_spacing: 5.0,
            button_pad_x: 10.0,
            button_pad_y: 4.0,
            interact_h: 28.0,
            card_gap_px: 9.0,
            small_caps: true,
        },
        (ThemeDesign::RedDragon, false) => Palette {
            light: false,
            name: "RedDragon",
            bg: c(18, 20, 25),
            sidebar: c(13, 15, 19),
            topbar: c(8, 9, 12),
            header: c(22, 25, 32),
            surface: c(26, 29, 36),
            surface_2: c(37, 41, 51),
            surface_3: c(46, 51, 63),
            border: c(48, 53, 66),
            border_soft: c(37, 42, 52),
            accent: c(255, 45, 45),
            accent_dim: c(74, 21, 24),
            accent_hover: c(255, 102, 102),
            on_accent: c(255, 255, 255),
            cyan: c(51, 170, 255),
            magenta: c(255, 96, 196),
            amber: c(255, 177, 59),
            red: c(255, 77, 77),
            purple: c(167, 139, 250),
            text: c(242, 243, 245),
            text_dim: c(196, 200, 208),
            muted: c(141, 148, 161),
            tab_text: c(166, 172, 185),
            sidebar_selected: c(59, 23, 27),
            sidebar_hover: c(255, 236, 236),
            tab_selected_fill: Color32::TRANSPARENT,
            tab_selected_text: c(255, 72, 72),
            tab_underline: 2.0,
            tab_radius: 2,
            header_title: c(222, 225, 232),
            icon: c(198, 203, 213),
            icon_dim: c(102, 108, 120),
            avatar: c(255, 45, 45),
            input_bg: c(14, 16, 21),
            selection_bg: c(82, 26, 30),
            track: c(62, 68, 82),
            knob: c(248, 248, 250),
            toggle_off: c(70, 76, 90),
            value_border: c(180, 54, 58),
            mesh_backplate: c(12, 14, 18),
            mesh_dim: [26, 30, 38],
            mesh_dim_stroke: c(56, 64, 80),
            strip_bg: c(14, 16, 21),
            toast_bg: c(28, 23, 28),
            overlay: Color32::from_rgba_unmultiplied(4, 5, 8, 200),
            card_selected: c(62, 24, 29),
            soft_fill: c(22, 25, 31),
            card_stroke: c(43, 48, 60),
            danger_fill: c(80, 24, 30),
            danger_stroke: c(190, 60, 66),
            danger_text: c(255, 226, 228),
            appbar_h: 36.0,
            header_h: 38.0,
            sidebar_w: 232.0,
            content_max: 1220.0,
            content_margin_x: 20.0,
            content_margin_y: 14.0,
            card_radius: 3,
            card_margin: 16,
            soft_radius: 3,
            button_radius: 4,
            pill_radius: 6,
            badge_radius: 3,
            nav_row_round: 2,
            nav_bar_w: 3.0,
            item_spacing: 8.0,
            button_pad_x: 13.0,
            button_pad_y: 6.0,
            interact_h: 31.0,
            card_gap_px: 13.0,
            small_caps: false,
        },
        (ThemeDesign::RedDragon, true) => Palette {
            light: true,
            name: "RedDragon Light",
            bg: c(244, 244, 246),
            sidebar: c(233, 234, 238),
            topbar: c(255, 255, 255),
            header: c(250, 250, 251),
            surface: c(255, 255, 255),
            surface_2: c(238, 240, 243),
            surface_3: c(225, 228, 233),
            border: c(203, 208, 216),
            border_soft: c(223, 226, 231),
            accent: c(198, 40, 40),
            accent_dim: c(247, 217, 217),
            accent_hover: c(164, 26, 26),
            on_accent: c(255, 255, 255),
            cyan: c(0, 110, 178),
            magenta: c(170, 38, 120),
            amber: c(158, 96, 0),
            red: c(198, 40, 40),
            purple: c(102, 62, 176),
            text: c(27, 28, 31),
            text_dim: c(61, 64, 71),
            muted: c(102, 107, 116),
            tab_text: c(80, 86, 96),
            sidebar_selected: c(245, 218, 218),
            sidebar_hover: c(60, 14, 16),
            tab_selected_fill: Color32::TRANSPARENT,
            tab_selected_text: c(198, 40, 40),
            tab_underline: 2.0,
            tab_radius: 2,
            header_title: c(50, 53, 60),
            icon: c(68, 72, 82),
            icon_dim: c(154, 159, 168),
            avatar: c(198, 40, 40),
            input_bg: c(247, 247, 249),
            selection_bg: c(247, 217, 217),
            track: c(196, 200, 208),
            knob: c(255, 255, 255),
            toggle_off: c(170, 175, 184),
            value_border: c(198, 40, 40),
            mesh_backplate: c(225, 228, 233),
            mesh_dim: [212, 216, 222],
            mesh_dim_stroke: c(170, 175, 184),
            strip_bg: c(228, 231, 236),
            toast_bg: c(255, 255, 255),
            overlay: Color32::from_rgba_unmultiplied(20, 16, 20, 115),
            card_selected: c(247, 217, 217),
            soft_fill: c(247, 247, 249),
            card_stroke: c(214, 218, 225),
            danger_fill: c(250, 228, 228),
            danger_stroke: c(198, 40, 40),
            danger_text: c(140, 16, 20),
            appbar_h: 36.0,
            header_h: 38.0,
            sidebar_w: 232.0,
            content_max: 1220.0,
            content_margin_x: 20.0,
            content_margin_y: 14.0,
            card_radius: 3,
            card_margin: 16,
            soft_radius: 3,
            button_radius: 4,
            pill_radius: 6,
            badge_radius: 3,
            nav_row_round: 2,
            nav_bar_w: 3.0,
            item_spacing: 8.0,
            button_pad_x: 13.0,
            button_pad_y: 6.0,
            interact_h: 31.0,
            card_gap_px: 13.0,
            small_caps: false,
        },
    }
}

/// Where the navigation and the page title sit for each design. The real apps differ here, so
/// each design changes the window layout, not only the colours and fonts.
/// - `Synapse`: Razer Synapse: a top app tab bar, a second title bar and a grouped left sidebar.
/// - `SidebarHero`: Logitech G HUB: left sidebar navigation and a large page title at the top of
///   the content area. No top bars, no status bar.
/// - `TopNav`: AMD Adrenalin: one horizontal tab row across the top, no sidebar, full-width pages.
/// - `Rail`: NVIDIA App: a narrow flat left rail and a compact title strip above the content.
/// - `BlockMenu`: RedDragon software: title bar, block-button left menu and a status bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chrome {
    Synapse,
    SidebarHero,
    TopNav,
    Rail,
    BlockMenu,
}

pub fn chrome_for(design: ThemeDesign) -> Chrome {
    match design {
        ThemeDesign::Synapse => Chrome::Synapse,
        ThemeDesign::GHub => Chrome::SidebarHero,
        ThemeDesign::Adrenalin => Chrome::TopNav,
        ThemeDesign::Nvidia => Chrome::Rail,
        ThemeDesign::RedDragon => Chrome::BlockMenu,
    }
}

thread_local! {
    static ACTIVE: Cell<Option<Palette>> = const { Cell::new(None) };
    static ACTIVE_CHROME: Cell<Chrome> = const { Cell::new(Chrome::Synapse) };
}

/// Window layout of the active design (where the navigation and page title sit).
pub fn chrome() -> Chrome {
    ACTIVE_CHROME.with(|cell| cell.get())
}

pub fn p() -> Palette {
    ACTIVE.with(|cell| cell.get()).unwrap_or_else(|| palette_for(ThemeDesign::Synapse, false))
}

/// Read the Windows app theme (AppsUseLightTheme). Returns false (dark) when it cannot be read.
pub fn system_prefers_light() -> bool {
    #[cfg(windows)]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
        let subkey: Vec<u16> = OsStr::new("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize")
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let value: Vec<u16> = OsStr::new("AppsUseLightTheme").encode_wide().chain(std::iter::once(0)).collect();
        let mut data: u32 = 0;
        let mut size = std::mem::size_of::<u32>() as u32;
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER as HKEY,
                subkey.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                &mut data as *mut u32 as *mut core::ffi::c_void,
                &mut size,
            )
        };
        status == 0 && data != 0
    }
    #[cfg(target_os = "linux")]
    {
        crate::driver::platform::system_prefers_light()
    }
    #[cfg(all(not(windows), not(target_os = "linux")))]
    {
        false
    }
}

pub fn resolve_light(color: ThemeColor) -> bool {
    match color {
        ThemeColor::Dark => false,
        ThemeColor::Light => true,
        ThemeColor::System => system_prefers_light(),
    }
}

pub fn apply(ctx: &egui::Context, design: ThemeDesign, light: bool) {
    let pal = palette_for(design, light);
    ACTIVE.with(|cell| cell.set(Some(pal)));
    ACTIVE_CHROME.with(|cell| cell.set(chrome_for(design)));

    let mut visuals = if pal.light { Visuals::light() } else { Visuals::dark() };
    visuals.panel_fill = pal.bg;
    visuals.window_fill = pal.surface;
    visuals.extreme_bg_color = pal.input_bg;
    visuals.faint_bg_color = pal.sidebar;
    visuals.code_bg_color = pal.input_bg;
    visuals.window_stroke = Stroke::new(1.0_f32, pal.border);
    visuals.window_corner_radius = CornerRadius::same(pal.card_radius);
    visuals.menu_corner_radius = CornerRadius::same(pal.soft_radius);
    visuals.override_text_color = Some(pal.text);
    visuals.hyperlink_color = pal.accent;
    visuals.warn_fg_color = pal.amber;
    visuals.error_fg_color = pal.red;
    visuals.selection.bg_fill = pal.selection_bg;
    visuals.selection.stroke = Stroke::new(1.0_f32, pal.accent);
    visuals.widgets.noninteractive.bg_fill = pal.surface;
    visuals.widgets.noninteractive.weak_bg_fill = pal.surface;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, pal.border_soft);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, pal.text_dim);
    visuals.widgets.inactive.bg_fill = pal.surface_2;
    visuals.widgets.inactive.weak_bg_fill = pal.surface_2;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, pal.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, pal.text);
    visuals.widgets.hovered.bg_fill = pal.surface_3;
    visuals.widgets.hovered.weak_bg_fill = pal.surface_3;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, pal.accent);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, pal.text);
    visuals.widgets.active.bg_fill = pal.selection_bg;
    visuals.widgets.active.weak_bg_fill = pal.selection_bg;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, pal.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, pal.text);
    visuals.widgets.open.bg_fill = pal.surface_2;
    visuals.widgets.open.weak_bg_fill = pal.surface_2;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, pal.accent);
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(pal.item_spacing, pal.item_spacing);
    style.spacing.button_padding = egui::vec2(pal.button_pad_x, pal.button_pad_y);
    style.spacing.interact_size = egui::vec2(38.0, pal.interact_h);
    style.spacing.window_margin = Margin::same(pal.card_margin);
    style.spacing.scroll.bar_width = 6.0;
    style.spacing.scroll.floating = true;
    // Round: control tooltips show when the pointer rests still for about one second.
    style.interaction.tooltip_delay = 1.0;
    style.text_styles = [
        // Text scale (Round 15): about 15 percent larger across the app for readability.
        (TextStyle::Heading, FontId::new(25.0, FontFamily::Proportional)),
        (TextStyle::Body, FontId::new(15.0, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(13.5, FontFamily::Monospace)),
        (TextStyle::Button, FontId::new(14.0, FontFamily::Proportional)),
        (TextStyle::Small, FontId::new(12.5, FontFamily::Proportional)),
    ]
    .into();
    ctx.set_style(style);
    ctx.request_repaint();
}

/// Keep the old entry point: sets up the default Synapse dark design.
pub fn setup(ctx: &egui::Context) {
    apply(ctx, ThemeDesign::Synapse, false);
}

// ---------------------------------------------------------------------------
// Dynamic colour and layout accessors (the active palette decides every value)
// ---------------------------------------------------------------------------

pub fn bg() -> Color32 { p().bg }
pub fn sidebar() -> Color32 { p().sidebar }
pub fn topbar() -> Color32 { p().topbar }
pub fn header() -> Color32 { p().header }
pub fn surface() -> Color32 { p().surface }
pub fn surface_2() -> Color32 { p().surface_2 }
pub fn surface_3() -> Color32 { p().surface_3 }
pub fn border() -> Color32 { p().border }
pub fn border_soft() -> Color32 { p().border_soft }
pub fn accent() -> Color32 { p().accent }
pub fn accent_dim() -> Color32 { p().accent_dim }
pub fn accent_hover() -> Color32 { p().accent_hover }
pub fn on_accent() -> Color32 { p().on_accent }
pub fn cyan() -> Color32 { p().cyan }
pub fn magenta() -> Color32 { p().magenta }
pub fn amber() -> Color32 { p().amber }
pub fn red() -> Color32 { p().red }
pub fn purple() -> Color32 { p().purple }
pub fn ink() -> Color32 { p().text }
pub fn text_dim() -> Color32 { p().text_dim }
pub fn muted_fg() -> Color32 { p().muted }
pub fn tab_text() -> Color32 { p().tab_text }
pub fn header_title() -> Color32 { p().header_title }
pub fn icon_color() -> Color32 { p().icon }
pub fn icon_dim() -> Color32 { p().icon_dim }
pub fn avatar_color() -> Color32 { p().avatar }
pub fn input_bg() -> Color32 { p().input_bg }
pub fn selection_bg() -> Color32 { p().selection_bg }
pub fn track_color() -> Color32 { p().track }
pub fn knob_color() -> Color32 { p().knob }
pub fn toggle_off() -> Color32 { p().toggle_off }
pub fn value_border() -> Color32 { p().value_border }
pub fn mesh_backplate() -> Color32 { p().mesh_backplate }
pub fn mesh_dim_rgb() -> [u8; 3] { p().mesh_dim }
pub fn mesh_dim_stroke() -> Color32 { p().mesh_dim_stroke }
pub fn strip_bg() -> Color32 { p().strip_bg }
pub fn toast_bg() -> Color32 { p().toast_bg }
pub fn overlay_color() -> Color32 { p().overlay }
pub fn card_selected() -> Color32 { p().card_selected }
pub fn soft_fill() -> Color32 { p().soft_fill }
pub fn card_stroke() -> Color32 { p().card_stroke }
pub fn danger_fill() -> Color32 { p().danger_fill }
pub fn danger_stroke() -> Color32 { p().danger_stroke }
pub fn danger_text() -> Color32 { p().danger_text }
pub fn card_radius() -> u8 { p().card_radius }
pub fn soft_radius() -> u8 { p().soft_radius }
pub fn button_radius() -> u8 { p().button_radius }
pub fn pill_radius() -> u8 { p().pill_radius }
pub fn badge_radius() -> u8 { p().badge_radius }
pub fn nav_row_round() -> u8 { p().nav_row_round }
pub fn nav_bar_w() -> f32 { p().nav_bar_w }
pub fn sidebar_w() -> f32 { p().sidebar_w }
pub fn content_max() -> f32 { p().content_max }
pub fn content_margin_x() -> f32 { p().content_margin_x }
pub fn content_margin_y() -> f32 { p().content_margin_y }
pub fn appbar_h() -> f32 { p().appbar_h }
pub fn header_h() -> f32 { p().header_h }
pub fn card_margin() -> i8 { p().card_margin }
pub fn card_gap_px() -> f32 { p().card_gap_px }
pub fn small_caps() -> bool { p().small_caps }
pub fn sidebar_selected() -> Color32 { p().sidebar_selected }
pub fn sidebar_hover() -> Color32 { p().sidebar_hover }
pub fn tab_selected_fill() -> Color32 { p().tab_selected_fill }
pub fn tab_selected_text() -> Color32 { p().tab_selected_text }
pub fn tab_underline() -> f32 { p().tab_underline }
pub fn tab_radius() -> u8 { p().tab_radius }
pub fn light() -> bool { p().light }
pub fn palette_name() -> &'static str { p().name }

pub fn h1(text: impl Into<String>) -> RichText {
    RichText::new(text).size(26.0).strong().color(ink())
}

pub fn h2(text: impl Into<String>) -> RichText {
    RichText::new(text).size(18.0).strong().color(ink())
}

pub fn h3(text: impl Into<String>) -> RichText {
    RichText::new(text).size(15.0).strong().color(ink())
}

pub fn body(text: impl Into<String>) -> RichText {
    RichText::new(text).size(14.5).color(text_dim())
}

pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text).size(13.0).color(muted_fg())
}

pub fn label(text: impl Into<String>) -> RichText {
    let text = text.into();
    if small_caps() {
        RichText::new(text.to_ascii_uppercase()).size(10.5).color(muted_fg()).strong()
    } else {
        RichText::new(text).size(12.0).color(muted_fg()).strong()
    }
}

pub fn mono(text: impl Into<String>) -> RichText {
    RichText::new(text).size(13.0).color(text_dim()).monospace()
}

pub fn accent_text(text: impl Into<String>) -> RichText {
    RichText::new(text).size(14.5).strong().color(accent())
}

pub fn card_frame() -> egui::Frame {
    let pal = p();
    egui::Frame::new()
        .fill(pal.surface)
        .stroke(Stroke::new(1.0_f32, pal.card_stroke))
        .corner_radius(CornerRadius::same(pal.card_radius))
        .inner_margin(Margin::same(pal.card_margin))
}

pub fn soft_frame() -> egui::Frame {
    let pal = p();
    egui::Frame::new()
        .fill(pal.soft_fill)
        .stroke(Stroke::new(1.0_f32, pal.border_soft))
        .corner_radius(CornerRadius::same(pal.soft_radius))
        .inner_margin(Margin::same(12))
}

pub fn banner_frame(color: Color32) -> egui::Frame {
    let fill = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), if p().light { 22 } else { 16 });
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 80)))
        .corner_radius(CornerRadius::same(soft_radius()))
        .inner_margin(Margin::same(12))
}

pub fn rgb_color(rgb: [u8; 3]) -> Color32 {
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}

pub fn alpha(color: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), a)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channel(v: u8) -> f32 {
        let c = v as f32 / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    }

    fn luminance(c: Color32) -> f32 {
        0.2126 * channel(c.r()) + 0.7152 * channel(c.g()) + 0.0722 * channel(c.b())
    }

    fn contrast(a: Color32, b: Color32) -> f32 {
        let (la, lb) = (luminance(a), luminance(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    fn assert_readable(pal: &Palette, design: ThemeDesign, light: bool) {
        let label = format!("{} {:?}", design.label(), light);
        assert_eq!(pal.light, light, "{label}: light flag");
        assert!(contrast(pal.text, pal.bg) >= 4.5, "{label}: main text on bg");
        assert!(contrast(pal.text, pal.surface) >= 4.5, "{label}: main text on card");
        assert!(contrast(pal.text_dim, pal.surface) >= 4.0, "{label}: dim text on card");
        assert!(contrast(pal.text_dim, pal.bg) >= 4.0, "{label}: dim text on bg");
        assert!(contrast(pal.muted, pal.surface) >= 3.0, "{label}: muted text on card");
        assert!(contrast(pal.tab_text, pal.topbar) >= 3.5, "{label}: tab text on top bar");
        assert!(contrast(pal.header_title, pal.header) >= 4.5, "{label}: header title");
        assert!(contrast(pal.accent, pal.surface) >= 3.0, "{label}: accent on card");
        assert!(contrast(pal.accent, pal.bg) >= 3.0, "{label}: accent on bg");
        assert!(contrast(pal.on_accent, pal.accent) >= 3.0, "{label}: text on accent");
        assert!(contrast(pal.card_selected, pal.surface) >= 1.05, "{label}: selected card");
        assert!(contrast(pal.text, pal.card_selected) >= 4.0, "{label}: text on selected card");
        assert!(contrast(pal.danger_text, pal.danger_fill) >= 4.0, "{label}: danger text");
        // A transparent selected fill leaves the top bar showing through, so test against it.
        let selected_tab_bg = if pal.tab_selected_fill == Color32::TRANSPARENT { pal.topbar } else { pal.tab_selected_fill };
        assert!(contrast(pal.tab_selected_text, selected_tab_bg) >= 3.0, "{label}: selected tab");
        assert!(contrast(pal.sidebar_hover, pal.sidebar) >= 3.0, "{label}: sidebar hover text");
    }

    #[test]
    fn every_design_has_a_readable_dark_and_light_palette() {
        for design in ThemeDesign::ALL {
            let dark = palette_for(design, false);
            let light = palette_for(design, true);
            assert_readable(&dark, design, false);
            assert_readable(&light, design, true);
            assert!(luminance(dark.bg) < 0.05, "{} dark bg is dark", design.label());
            assert!(luminance(light.bg) > 0.6, "{} light bg is light", design.label());
            assert_ne!(dark.accent, light.accent, "{} light accent must darken for contrast", design.label());
            assert!(light.card_radius == dark.card_radius, "{} keeps its shape in light", design.label());
        }
    }

    #[test]
    fn the_five_designs_differ_in_colour_and_shape() {
        let synapse = palette_for(ThemeDesign::Synapse, false);
        let ghub = palette_for(ThemeDesign::GHub, false);
        let adrenalin = palette_for(ThemeDesign::Adrenalin, false);
        let nvidia = palette_for(ThemeDesign::Nvidia, false);
        let redragon = palette_for(ThemeDesign::RedDragon, false);
        assert_ne!(ghub.bg, synapse.bg);
        assert_ne!(ghub.card_radius, synapse.card_radius);
        assert_ne!(adrenalin.accent, synapse.accent);
        assert!(adrenalin.card_radius <= 2, "Adrenalin uses sharp corners");
        assert_ne!(nvidia.accent, synapse.accent);
        assert!(nvidia.small_caps, "Nvidia uses small caps labels");
        assert!(nvidia.sidebar_w < synapse.sidebar_w, "Nvidia uses a narrower sidebar");
        assert_ne!(redragon.accent, synapse.accent);
        assert_ne!(redragon.sidebar_w, synapse.sidebar_w);
        for (name, pal) in [("GHub", &ghub), ("Adrenalin", &adrenalin), ("Nvidia", &nvidia), ("RedDragon", &redragon)] {
            assert_ne!(pal.bg, synapse.bg, "{name} bg");
            assert_ne!(pal.accent, synapse.accent, "{name} accent");
            assert!(pal.sidebar_w >= 200.0 && pal.sidebar_w <= 250.0, "{name} sidebar width");
        }
    }

    #[test]
    fn each_design_has_its_own_window_layout() {
        use Chrome::*;
        assert_eq!(chrome_for(ThemeDesign::Synapse), Synapse);
        assert_eq!(chrome_for(ThemeDesign::GHub), SidebarHero);
        assert_eq!(chrome_for(ThemeDesign::Adrenalin), TopNav);
        assert_eq!(chrome_for(ThemeDesign::Nvidia), Rail);
        assert_eq!(chrome_for(ThemeDesign::RedDragon), BlockMenu);
        for (i, a) in ThemeDesign::ALL.iter().enumerate() {
            for b in ThemeDesign::ALL.iter().skip(i + 1) {
                assert_ne!(chrome_for(*a), chrome_for(*b), "{} and {} must use different window layouts", a.label(), b.label());
            }
        }
    }

    #[test]
    fn old_state_without_theme_fields_defaults_to_synapse_dark() {
        let settings: crate::core::state::UserSettings = serde_json::from_str("{}").expect("defaults");
        assert_eq!(settings.theme_design, ThemeDesign::Synapse);
        assert_eq!(settings.theme_color, ThemeColor::Dark);
        let roundtrip = serde_json::to_string(&settings).expect("encode");
        let back: crate::core::state::UserSettings = serde_json::from_str(&roundtrip).expect("decode");
        assert_eq!(back.theme_design, ThemeDesign::Synapse);
        assert_eq!(back.theme_color, ThemeColor::Dark);
        for design in ThemeDesign::ALL {
            for color in ThemeColor::ALL {
                let mut s = crate::core::state::UserSettings::default();
                s.theme_design = design;
                s.theme_color = color;
                let json = serde_json::to_string(&s).expect("encode");
                let back: crate::core::state::UserSettings = serde_json::from_str(&json).expect("decode");
                assert_eq!(back.theme_design, design);
                assert_eq!(back.theme_color, color);
            }
        }
    }
}
