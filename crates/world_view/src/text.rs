//! Presentation-only, bounded glyph cache. No font data is bundled with the game.
use crate::{Frame,WIDTH,HEIGHT};
#[derive(Clone)]
pub struct RasterGlyph {pub width:usize,pub height:usize,pub top:i32,pub alpha:Vec<u8>}
pub trait TextRasterizer {fn glyph(&self,ch:char)->Option<RasterGlyph>;}
pub fn advance(ch:char)->usize {if ch.is_ascii(){6}else{14}}
pub fn fit(text:&str,pixels:usize)->String {
    let mut used=0;let mut out=String::new();for ch in text.chars(){let n=advance(ch);if used+n>pixels{break;}out.push(ch);used+=n;}out
}
impl Frame {
    pub fn set_text_rasterizer(&mut self,source:Box<dyn TextRasterizer>) {self.text_source=Some(source);self.text_cache.clear();}
    pub fn text(&mut self,x:i32,y:i32,text:&str,c:u32,scale:i32) {
        if !(1..=4).contains(&scale){return;}
        let mut px=x;let mut py=y;
        for ch in text.chars().take(8192) {
            if ch=='\n' {px=x;py+=16*scale;continue;}
            if ch.is_ascii() {
                for (row,bits) in crate::glyph(ch.to_ascii_uppercase()).into_iter().enumerate(){for col in 0..5{if bits&(1<<(4-col))!=0{self.rect(px+col*scale,py+row as i32*scale,scale,scale,c);}}}
            } else {
                if !self.text_cache.contains_key(&ch) {
                    if self.text_cache.len()>=2048 {self.text_cache.clear();}
                    let bitmap=self.text_source.as_ref().and_then(|s|s.glyph(ch)).filter(|g|g.width<=64&&g.height<=64&&g.alpha.len()==g.width*g.height&&(-64..=64).contains(&g.top));
                    self.text_cache.insert(ch,bitmap);
                }
                if let Some(Some(g))=self.text_cache.get(&ch) {
                    // Disjoint fields: cached alpha is read while the framebuffer is written.
                    for gy in 0..g.height {for gx in 0..g.width {
                        let alpha=u32::from(g.alpha[gy*g.width+gx]);if alpha==0{continue;}
                        for dy in 0..scale {for dx in 0..scale {
                            let xx=px+gx as i32*scale+dx;let yy=py+(gy as i32+g.top)*scale+dy;
                            if xx<0||yy<0||xx>=WIDTH as i32||yy>=HEIGHT as i32{continue;}
                            let p=&mut self.pixels[yy as usize*WIDTH+xx as usize];let old=*p;
                            let channel=|shift:u32|((((c>>shift)&255u32)*alpha+((old>>shift)&255u32)*(255u32-alpha))/255u32)<<shift;
                            *p=channel(16)|channel(8)|channel(0);
                        }}
                    }}
                }else{self.outline(px,py,12*scale,12*scale,c);}
            }
            px+=advance(ch) as i32*scale;
        }
    }
    /// Character-based wrapping handles Chinese and long unbroken identifiers without byte slicing.
    pub fn wrapped(&mut self,x:i32,mut y:i32,text:&str,width:usize,max_lines:usize,c:u32) {
        let mut line=String::new();let mut used=0;let mut lines=0;
        if width==0||max_lines==0{return;}
        for ch in text.chars().take(8192) {
            let n=advance(ch);
            if ch=='\n'||used+n>width.saturating_mul(6) {
                self.text(x,y,&line,c,1);y+=16;line.clear();used=0;lines+=1;if lines>=max_lines{return;}
                if ch=='\n'{continue;}
            }
            line.push(ch);used+=n;
        }
        if !line.is_empty(){self.text(x,y,&line,c,1);}
    }
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn mixed_text_truncation_never_splits_utf8(){assert_eq!(fit("桥A水",20),"桥A");assert_eq!(fit("桥",13),"");}
    #[test] fn zero_line_wrapping_does_not_draw(){let mut f=Frame::new();f.wrapped(0,0,"word",4,0,1);assert!(f.pixels.iter().all(|p|*p==0));}
    struct Oversize;
    impl TextRasterizer for Oversize {fn glyph(&self,_:char)->Option<RasterGlyph>{Some(RasterGlyph{width:65,height:1,top:0,alpha:vec![255;65]})}}
    #[test] fn oversized_font_output_is_rejected(){let mut f=Frame::new();f.set_text_rasterizer(Box::new(Oversize));f.text(0,0,"桥",0xffffff,1);assert!(f.text_cache[&'桥'].is_none());}
    struct AlphaRamp;
    impl TextRasterizer for AlphaRamp {
        fn glyph(&self,_:char)->Option<RasterGlyph>{Some(RasterGlyph{width:3,height:1,top:0,alpha:vec![0,128,255]})}
    }
    #[test] fn glyph_alpha_blends_rgb_channels_without_cross_channel_leakage(){
        let mut f=Frame::new();f.pixels.fill(0x204080);
        f.set_text_rasterizer(Box::new(AlphaRamp));f.text(0,0,"桥",0xff8040,1);
        assert_eq!(&f.pixels[..3],&[0x204080,0x8f605f,0xff8040]);
    }
}
