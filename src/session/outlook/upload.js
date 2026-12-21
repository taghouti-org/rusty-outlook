({args}) => {
    const {index,offset,data}=args;
    if (!index && !offset) document.rustyOutlookUploads=[];
    const files=document.rustyOutlookUploads;
    if (!files) return null;
    if (!offset && index === files.length) files.push({length:0,parts:[]});
    const file=files[index];
    if (!file || file.length !== offset) return null;
    const raw=atob(data), chunk=new Uint8Array(raw.length);
    for (let i=0;i<raw.length;i++) chunk[i]=raw.charCodeAt(i);
    file.parts.push(chunk);
    file.length+=chunk.length;
    return {length:file.length};
}
