//! Optional system-font presentation adapter. No operating-system font is redistributed.
use std::path::{Path,PathBuf};
use world_runtime::{Error,Result};
use world_view::{RasterGlyph,TextRasterizer};
pub struct SystemFont(fontdue::Font);
impl TextRasterizer for SystemFont {
    fn glyph(&self,ch:char)->Option<RasterGlyph> {
        if self.0.lookup_glyph_index(ch)==0{return None;}
        let (m,alpha)=self.0.rasterize(ch,12.0);
        Some(RasterGlyph{width:m.width,height:m.height,top:12-m.height as i32-m.ymin,alpha})
    }
}
fn read(path:&Path)->Result<SystemFont> {
    if std::fs::metadata(path)?.len()>64*1024*1024 {return Err(Error::invalid("font exceeds 64 MiB"));}
    let bytes=std::fs::read(path)?;
    let font=fontdue::Font::from_bytes(bytes,fontdue::FontSettings::default()).map_err(Error::invalid)?;
    if "工程水源暂停继续".chars().any(|ch|font.lookup_glyph_index(ch)==0) {return Err(Error::invalid("font lacks required Chinese glyphs"));}
    Ok(SystemFont(font))
}
pub fn load(explicit:Option<&Path>)->Result<Option<SystemFont>> {
    if let Some(path)=explicit {return read(path).map(Some);}
    let mut candidates:Vec<PathBuf>=vec![
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc".into(),
        "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc".into(),
        "/System/Library/Fonts/PingFang.ttc".into(),
        "/System/Library/Fonts/STHeiti Light.ttc".into(),
    ];
    if let Some(windows)=std::env::var_os("WINDIR") {candidates.push(PathBuf::from(windows).join("Fonts/msyh.ttc"));}
    for p in candidates {if p.is_file(){if let Ok(f)=read(&p){return Ok(Some(f));}}}
    Ok(None)
}
