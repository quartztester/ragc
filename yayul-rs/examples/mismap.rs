use std::collections::BTreeMap;
fn main(){
 let a=yayul_rs::assemble(std::path::Path::new("/home/erik/workspace/agc-tools-virtualagc/Luminary116/MAIN.agc")).unwrap();
 let mut m:BTreeMap<(String,String),usize>=BTreeMap::new();
 for (b,o,name) in &a.code_words {
   let w=a.word(*b,*o);
   if let Ok(i)=ragc_core::disasm::disasm((0o6000+*o) as u16,w){
     let mn=format!("{:?}",i.mnem);
     if mn!=*name { *m.entry((name.to_string(),mn)).or_default()+=1; }
   } else { *m.entry((name.to_string(),"ERR".into())).or_default()+=1; }
 }
 for ((n,mn),c) in m { println!("{n:10} -> {mn:10} {c}"); }
}
