//! Frame-scoped `RenderBackend` adapter over `NativeBackend` +
//! `&Canvas`. Lifetime-bound to the `SharedSkiaContext::with_frame`
//! closure body.
use super::{
    frame_generated_fill::FillTarget, frame_resources::FrameRenderer, frame_texture::TextureTarget,
};
use op_editor_ui::{
    Color, ImageAdjustments, ImageBlendMode, ImageDrawMode, Point2D, Rect, RenderBackend,
    TextBaselineRequest, TextLayout,
};
use std::rc::Rc;
pub struct NativeFrameBackend<'a> {
    pub(super) be: FrameRenderer<'a>,
    pub(super) canvas: &'a skia_safe::Canvas,
    pub(super) texture: Option<Rc<TextureTarget>>,
    pub(super) generated_fill: Option<Rc<FillTarget>>,
}

impl<'a> RenderBackend for NativeFrameBackend<'a> {
    fn begin_frame(&mut self) {}
    fn end_frame(&mut self) {}

    fn with_texture_layer(
        &mut self,
        layer: op_editor_ui::render_backend::TextureLayer,
        paint: &mut dyn FnMut(&mut dyn RenderBackend),
    ) -> bool {
        self.paint_texture_layer(layer, paint)
    }

    fn draw_texture_shader(
        &mut self,
        shader: &op_editor_ui::render_backend::TextureShader<'_>,
    ) -> bool {
        self.draw_captured_shader(shader)
    }

    fn apply_texture_filter(
        &mut self,
        bounds: Rect,
        filter: op_editor_ui::render_backend::TextureFilter,
    ) {
        self.filter_texture_layer(bounds, filter);
    }

    fn fill_rect(&mut self, rect: Rect, color: Color) {
        self.be.rw().fill_rect(self.canvas, rect, color);
    }

    fn stroke_rect(&mut self, rect: Rect, color: Color, width: f32) {
        self.be.rw().stroke_rect(self.canvas, rect, color, width);
    }

    fn draw_text(&mut self, layout: &TextLayout, origin: Point2D) {
        self.be.rw().draw_text(self.canvas, layout, origin);
    }

    fn clip_rect(&mut self, rect: Rect) {
        self.be.rw().clip_rect(self.canvas, rect);
    }
    fn clip_round_rect(&mut self, rect: Rect, radius: f32) {
        self.be.rw().clip_round_rect(self.canvas, rect, radius);
    }
    fn clip_round_rect_per_corner(&mut self, rect: Rect, radii: [f32; 4]) {
        self.be
            .rw()
            .clip_round_rect_per_corner(self.canvas, rect, radii);
    }
    fn clip_oval(&mut self, bounds: Rect) {
        self.be.rw().clip_oval(self.canvas, bounds);
    }
    fn clip_polygon(&mut self, points: &[Point2D]) {
        self.be.rw().clip_polygon(self.canvas, points);
    }
    fn try_clip_svg_path_in_rect(
        &mut self,
        d: &str,
        rect: Rect,
        even_odd: bool,
        difference: bool,
    ) -> bool {
        self.be
            .rw()
            .clip_fitted_svg(self.canvas, d, rect, even_odd, difference)
    }
    fn save(&mut self) {
        let _ = self.be.rw().save(self.canvas);
    }

    fn push_blur_layer(&mut self, sigma: f32) {
        self.be.rw().push_blur_layer(self.canvas, sigma);
        self.note_non_sampleable_layer();
    }

    fn push_composite_layer(&mut self, bounds: Rect, opacity: f32, mode: ImageBlendMode) {
        self.be
            .rw()
            .push_composite_layer(self.canvas, bounds, opacity, mode);
        self.note_non_sampleable_layer();
    }

    fn supports_pixel_masks(&self) -> bool {
        true
    }

    fn push_mask_source_layer(&mut self, luminance: bool) {
        self.be.rw().push_mask_source_layer(self.canvas, luminance);
        self.note_mask_source_layer();
    }

    fn push_blend_layer(&mut self, mode: ImageBlendMode) {
        self.be.rw().push_blend_layer(self.canvas, mode);
        self.note_non_sampleable_layer();
    }

    fn push_backdrop_blur_layer(&mut self, sigma: f32) {
        self.be.rw().push_backdrop_blur_layer(self.canvas, sigma);
        self.note_non_sampleable_layer();
    }

    fn restore(&mut self) {
        self.note_texture_restore();
        self.be.rw().restore(self.canvas);
    }

    fn translate(&mut self, offset: Point2D) {
        self.be.rw().translate(self.canvas, offset);
    }

    fn scale(&mut self, scale: Point2D, pivot: Point2D) {
        self.be.rw().scale(self.canvas, scale, pivot);
    }

    fn rotate(&mut self, radians: f32, pivot: Point2D) {
        self.be.rw().rotate(self.canvas, radians, pivot);
    }

    fn stroke_line(&mut self, from: Point2D, to: Point2D, color: Color, width: f32) {
        self.be
            .rw()
            .stroke_line(self.canvas, from, to, color, width);
    }

    fn fill_round_rect(&mut self, rect: Rect, radius: f32, color: Color) {
        self.be
            .rw()
            .fill_round_rect(self.canvas, rect, radius, color);
    }

    fn fill_round_rect_per_corner(&mut self, rect: Rect, radii: [f32; 4], color: Color) {
        self.be
            .rw()
            .fill_round_rect_per_corner(self.canvas, rect, radii, color);
    }

    fn fill_drop_shadow(&mut self, rect: Rect, radius: f32, blur: f32, color: Color) {
        self.be
            .rw()
            .fill_drop_shadow(self.canvas, rect, radius, blur, color);
    }

    fn stroke_round_rect(&mut self, rect: Rect, radius: f32, color: Color, width: f32) {
        self.be
            .rw()
            .stroke_round_rect(self.canvas, rect, radius, color, width);
    }

    fn stroke_round_rect_per_corner(
        &mut self,
        rect: Rect,
        radii: [f32; 4],
        color: Color,
        width: f32,
    ) {
        self.be
            .rw()
            .stroke_round_rect_per_corner(self.canvas, rect, radii, color, width);
    }

    fn stroke_svg_path(&mut self, d: &str, top_left: Point2D, size: f32, color: Color, width: f32) {
        self.be
            .rw()
            .stroke_svg_path(self.canvas, d, top_left, size, color, width);
    }

    fn fill_svg_path(&mut self, d: &str, top_left: Point2D, size: f32, viewbox: f32, color: Color) {
        self.be
            .rw()
            .fill_svg_path(self.canvas, d, top_left, size, viewbox, color);
    }

    fn fill_svg_path_with_fill_rule(
        &mut self,
        d: &str,
        top_left: Point2D,
        size: f32,
        viewbox: f32,
        color: Color,
        even_odd: bool,
    ) {
        self.be.rw().fill_svg_path_with_fill_rule(
            self.canvas,
            d,
            top_left,
            size,
            viewbox,
            color,
            even_odd,
        );
    }

    fn fill_svg_path_in_rect(&mut self, d: &str, rect: Rect, color: Color) {
        self.be
            .rw()
            .fill_svg_path_in_rect(self.canvas, d, rect, color);
    }

    fn fill_svg_path_in_rect_with_fill_rule(
        &mut self,
        d: &str,
        rect: Rect,
        color: Color,
        even_odd: bool,
    ) {
        self.be
            .rw()
            .fill_svg_path_in_rect_with_fill_rule(self.canvas, d, rect, color, even_odd);
    }

    fn stroke_svg_path_in_rect(&mut self, d: &str, rect: Rect, color: Color, width: f32) {
        self.be
            .rw()
            .stroke_svg_path_in_rect(self.canvas, d, rect, color, width);
    }
    fn stroke_patterned_path(&mut self, path: op_editor_ui::render_backend::PatternedPath<'_>) {
        self.be.rw().stroke_patterned_path(self.canvas, path);
    }
    fn fill_svg_path_in_rect_linear_gradient(
        &mut self,
        d: &str,
        rect: Rect,
        stops: &[(f32, Color)],
        angle_deg: f32,
        opacity: f32,
    ) {
        self.be.rw().fill_svg_path_in_rect_linear_gradient(
            self.canvas,
            d,
            rect,
            stops,
            angle_deg,
            opacity,
        );
    }

    fn fill_svg_path_in_rect_linear_gradient_with_fill_rule(
        &mut self,
        d: &str,
        rect: Rect,
        stops: &[(f32, Color)],
        angle_deg: f32,
        opacity: f32,
        even_odd: bool,
    ) {
        self.be
            .rw()
            .fill_svg_path_in_rect_linear_gradient_with_fill_rule(
                self.canvas,
                d,
                rect,
                stops,
                angle_deg,
                opacity,
                even_odd,
            );
    }

    #[allow(clippy::too_many_arguments)]
    fn fill_svg_path_in_rect_radial_gradient(
        &mut self,
        d: &str,
        rect: Rect,
        stops: &[(f32, Color)],
        cx_frac: f32,
        cy_frac: f32,
        radius_frac: f32,
        opacity: f32,
    ) {
        self.be.rw().fill_svg_path_in_rect_radial_gradient(
            self.canvas,
            d,
            rect,
            stops,
            cx_frac,
            cy_frac,
            radius_frac,
            opacity,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn fill_svg_path_in_rect_radial_gradient_with_fill_rule(
        &mut self,
        d: &str,
        rect: Rect,
        stops: &[(f32, Color)],
        cx_frac: f32,
        cy_frac: f32,
        radius_frac: f32,
        opacity: f32,
        even_odd: bool,
    ) {
        self.be
            .rw()
            .fill_svg_path_in_rect_radial_gradient_with_fill_rule(
                self.canvas,
                d,
                rect,
                stops,
                cx_frac,
                cy_frac,
                radius_frac,
                opacity,
                even_odd,
            );
    }

    #[allow(clippy::too_many_arguments)]
    fn fill_inner_shadow_svg_path(
        &mut self,
        d: &str,
        rect: Rect,
        offset_x: f32,
        offset_y: f32,
        blur: f32,
        color: Color,
    ) {
        self.be.rw().fill_inner_shadow_svg_path(
            self.canvas,
            d,
            rect,
            offset_x,
            offset_y,
            blur,
            color,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn fill_inner_shadow_svg_path_with_fill_rule(
        &mut self,
        d: &str,
        rect: Rect,
        offset_x: f32,
        offset_y: f32,
        blur: f32,
        color: Color,
        even_odd: bool,
    ) {
        self.be.rw().fill_inner_shadow_svg_path_with_fill_rule(
            self.canvas,
            d,
            rect,
            offset_x,
            offset_y,
            blur,
            color,
            even_odd,
        );
    }

    fn fill_oval(&mut self, bounds: Rect, color: Color) {
        self.be.rw().fill_oval(self.canvas, bounds, color);
    }

    fn stroke_oval(&mut self, bounds: Rect, color: Color, width: f32) {
        self.be.rw().stroke_oval(self.canvas, bounds, color, width);
    }

    fn fill_polygon(&mut self, points: &[Point2D], color: Color) {
        self.be.rw().fill_polygon(self.canvas, points, color);
    }

    fn stroke_polygon(&mut self, points: &[Point2D], color: Color, width: f32) {
        self.be
            .rw()
            .stroke_polygon(self.canvas, points, color, width);
    }

    fn fill_dots(&mut self, centers: &[Point2D], radius: f32, color: Color) {
        self.be.rw().fill_dots(self.canvas, centers, radius, color);
    }

    fn image_decoded(&mut self, image_id: u64, encoded: &[u8], max_edge_px: u32) -> bool {
        self.be.rw().image_decoded(image_id, encoded, max_edge_px)
    }

    fn image_resident(&mut self, image_id: u64) -> bool {
        self.be.rw().image_resident(image_id)
    }

    fn draw_image_thumb(&mut self, rect: Rect, image_id: u64, jpeg: &[u8]) {
        self.be
            .rw()
            .draw_image_thumb(self.canvas, rect, image_id, jpeg);
    }

    fn draw_image(&mut self, rect: Rect, image_id: u64, encoded: &[u8]) {
        self.be
            .rw()
            .draw_image(self.canvas, rect, image_id, encoded);
    }

    fn draw_image_with_mode(
        &mut self,
        rect: Rect,
        image_id: u64,
        encoded: &[u8],
        mode: ImageDrawMode,
    ) {
        self.be
            .rw()
            .draw_image_with_mode(self.canvas, rect, image_id, encoded, mode);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_image_with_options(
        &mut self,
        rect: Rect,
        image_id: u64,
        encoded: &[u8],
        mode: ImageDrawMode,
        adjustments: ImageAdjustments,
        opacity: f32,
        corner_radius: f32,
    ) {
        self.be.rw().draw_image_with_options(
            self.canvas,
            rect,
            image_id,
            encoded,
            mode,
            adjustments,
            opacity,
            corner_radius,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_image_with_options_and_transform(
        &mut self,
        rect: Rect,
        image_id: u64,
        encoded: &[u8],
        mode: ImageDrawMode,
        adjustments: ImageAdjustments,
        opacity: f32,
        corner_radius: f32,
        transform: Option<[f32; 6]>,
    ) {
        self.be.rw().draw_image_with_options_and_transform(
            self.canvas,
            rect,
            image_id,
            encoded,
            mode,
            adjustments,
            opacity,
            corner_radius,
            transform,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_image_with_options_transform_and_blend(
        &mut self,
        rect: Rect,
        image_id: u64,
        encoded: &[u8],
        mode: ImageDrawMode,
        adjustments: ImageAdjustments,
        opacity: f32,
        corner_radius: f32,
        transform: Option<[f32; 6]>,
        blend_mode: ImageBlendMode,
    ) {
        self.be.rw().draw_image_with_options_transform_and_blend(
            self.canvas,
            rect,
            image_id,
            encoded,
            mode,
            adjustments,
            opacity,
            corner_radius,
            transform,
            blend_mode,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_image_with_options_transform_blend_and_tile_scale(
        &mut self,
        rect: Rect,
        image_id: u64,
        encoded: &[u8],
        mode: ImageDrawMode,
        adjustments: ImageAdjustments,
        opacity: f32,
        corner_radius: f32,
        transform: Option<[f32; 6]>,
        blend_mode: ImageBlendMode,
        original_size: Option<[f32; 2]>,
        tile_scale: f32,
    ) {
        self.be
            .rw()
            .draw_image_with_options_transform_blend_and_tile_scale(
                self.canvas,
                rect,
                image_id,
                encoded,
                mode,
                adjustments,
                opacity,
                corner_radius,
                transform,
                blend_mode,
                original_size,
                tile_scale,
            );
    }

    fn fill_linear_gradient_rect(
        &mut self,
        rect: Rect,
        line: [Point2D; 2],
        stops: &[(f32, Color)],
        opacity: f32,
    ) {
        self.be
            .rw()
            .fill_linear_gradient_rect(self.canvas, rect, line, stops, opacity);
    }
    fn fill_affine_radial_gradient_rect(
        &mut self,
        rect: Rect,
        matrix: [f32; 6],
        stops: &[(f32, Color)],
        opacity: f32,
    ) {
        self.be
            .rw()
            .fill_affine_radial_gradient_rect(self.canvas, rect, matrix, stops, opacity);
    }
    fn fill_round_rect_linear_gradient(
        &mut self,
        rect: Rect,
        radius: f32,
        stops: &[(f32, Color)],
        angle_deg: f32,
        opacity: f32,
    ) {
        self.be.rw().fill_round_rect_linear_gradient(
            self.canvas,
            rect,
            radius,
            stops,
            angle_deg,
            opacity,
        );
    }

    fn fill_round_rect_linear_gradient_per_corner(
        &mut self,
        rect: Rect,
        radii: [f32; 4],
        stops: &[(f32, Color)],
        angle_deg: f32,
        opacity: f32,
    ) {
        let _ = self.be.rw().save(self.canvas);
        self.be
            .rw()
            .clip_round_rect_per_corner(self.canvas, rect, radii);
        self.be.rw().fill_round_rect_linear_gradient(
            self.canvas,
            rect,
            0.0,
            stops,
            angle_deg,
            opacity,
        );
        self.be.rw().restore(self.canvas);
    }

    #[allow(clippy::too_many_arguments)]
    fn fill_round_rect_radial_gradient(
        &mut self,
        rect: Rect,
        radius: f32,
        stops: &[(f32, Color)],
        cx_frac: f32,
        cy_frac: f32,
        radius_frac: f32,
        opacity: f32,
    ) {
        self.be.rw().fill_round_rect_radial_gradient(
            self.canvas,
            rect,
            radius,
            stops,
            cx_frac,
            cy_frac,
            radius_frac,
            opacity,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn fill_round_rect_radial_gradient_per_corner(
        &mut self,
        rect: Rect,
        radii: [f32; 4],
        stops: &[(f32, Color)],
        cx_frac: f32,
        cy_frac: f32,
        radius_frac: f32,
        opacity: f32,
    ) {
        let _ = self.be.rw().save(self.canvas);
        self.be
            .rw()
            .clip_round_rect_per_corner(self.canvas, rect, radii);
        self.be.rw().fill_round_rect_radial_gradient(
            self.canvas,
            rect,
            0.0,
            stops,
            cx_frac,
            cy_frac,
            radius_frac,
            opacity,
        );
        self.be.rw().restore(self.canvas);
    }

    fn fill_round_rect_mesh_gradient(
        &mut self,
        rect: Rect,
        radius: f32,
        rows: u32,
        cols: u32,
        colors: &[Color],
        opacity: f32,
    ) {
        self.be.rw().fill_round_rect_mesh_gradient(
            self.canvas,
            rect,
            radius,
            rows,
            cols,
            colors,
            opacity,
        );
    }

    fn fill_round_rect_mesh_gradient_per_corner(
        &mut self,
        rect: Rect,
        radii: [f32; 4],
        rows: u32,
        cols: u32,
        colors: &[Color],
        opacity: f32,
    ) {
        let _ = self.be.rw().save(self.canvas);
        self.be
            .rw()
            .clip_round_rect_per_corner(self.canvas, rect, radii);
        self.be.rw().fill_round_rect_mesh_gradient(
            self.canvas,
            rect,
            0.0,
            rows,
            cols,
            colors,
            opacity,
        );
        self.be.rw().restore(self.canvas);
    }

    fn try_fill_adaptive_contrast_mask(
        &mut self,
        rect: Rect,
        mask_sksl: &'static str,
        uniforms: &[(&str, &[f32])],
        opacity: f32,
    ) -> bool {
        self.be.rw().try_fill_adaptive_contrast_mask(
            self.canvas,
            rect,
            mask_sksl,
            uniforms,
            opacity,
        )
    }

    fn fill_round_rect_shader(
        &mut self,
        rect: Rect,
        radius: f32,
        sksl: &str,
        uniforms: &[(&str, &[f32])],
        opacity: f32,
        fallback: Color,
    ) {
        self.be.rw().fill_round_rect_shader(
            self.canvas,
            rect,
            radius,
            sksl,
            uniforms,
            opacity,
            fallback,
        );
    }

    fn fill_round_rect_shader_per_corner(
        &mut self,
        rect: Rect,
        radii: [f32; 4],
        sksl: &str,
        uniforms: &[(&str, &[f32])],
        opacity: f32,
        fallback: Color,
    ) {
        let _ = self.be.rw().save(self.canvas);
        self.be
            .rw()
            .clip_round_rect_per_corner(self.canvas, rect, radii);
        self.be.rw().fill_round_rect_shader(
            self.canvas,
            rect,
            0.0,
            sksl,
            uniforms,
            opacity,
            fallback,
        );
        self.be.rw().restore(self.canvas);
    }

    fn resize(&mut self, _width: u32, _height: u32) {}
    fn dpi_scale(&self) -> f32 {
        self.painter_dpi()
    }
    fn measure_text(&mut self, text: &str, font_size: f32) -> f32 {
        self.be.rw().measure_text(text, font_size)
    }
    fn measure_text_weighted(&mut self, text: &str, font_size: f32, weight: u16) -> f32 {
        self.be.rw().measure_text_weighted(text, font_size, weight)
    }
    fn text_ascent(&mut self, font_size: f32, weight: u16) -> f32 {
        self.be.rw().text_ascent(font_size, weight)
    }
    fn text_ascent_family(&mut self, font_size: f32, family: &str, weight: u16) -> f32 {
        self.be.rw().text_ascent_family(font_size, family, weight)
    }
    fn text_first_baseline(&mut self, request: &TextBaselineRequest<'_>) -> f32 {
        self.be.rw().text_first_baseline(request)
    }
    fn measure_text_styled(
        &mut self,
        text: &str,
        font_size: f32,
        weight: u16,
        italic: bool,
    ) -> f32 {
        self.be
            .rw()
            .measure_text_styled(text, font_size, weight, italic)
    }

    fn measure_text_family(&mut self, text: &str, font_size: f32, family: &str) -> f32 {
        self.be.rw().measure_text_family(text, font_size, family)
    }
    fn measure_text_family_styled(
        &mut self,
        text: &str,
        font_size: f32,
        family: &str,
        weight: u16,
        italic: bool,
    ) -> f32 {
        self.be
            .rw()
            .measure_text_family_styled(text, font_size, family, weight, italic)
    }
}
